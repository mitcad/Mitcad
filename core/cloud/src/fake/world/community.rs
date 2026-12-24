// SPDX-License-Identifier: MIT
//! The fake service's community (mitcad#2335, `api/openapi.yaml` tag
//! `community`): the gallery's categories and licences with their fork
//! rules, the search over the current publications (full text over the
//! title, tags, category and description, a category, pages by an offset
//! cursor up to `max_page_depth` results), a publication's page, its
//! thumbnail and images (PNG pictures made here), and the fork into the
//! caller's personal space (signed in with an account; a copy of the
//! designs' newest versions, where the service references them; with
//! `reuse` an earlier fork of the caller's in the same place answered
//! again, mitcad#2360), and a draft's fork (`POST /projects/{id}/fork`).
//!
//! The gallery's calls are public: they answer with or without a sign-in.
//! The search and Explore over projects (`GET /projects`, the service's
//! v0.7: every public project of a personal space from its first save, a
//! draft or published, flat) take tags, every one of which must match, at
//! most five (mitcad#2386). A publication opened without a fork is
//! `community_open.rs`'s. The test script's control `/fake/community`: the
//! publications, the forks made and how many were opened.

use mitcad_model::file::utc_text;
use serde_json::{Value, json};

use super::community_open::OpenWorld;
use super::{World, now};
use crate::fake::http::{Request, Response};
use crate::types::Role;

/// A publication of the gallery.
pub struct PublicationRow {
    pub id: String,
    pub short_id: String,
    /// The project it publishes (its files are the designs).
    pub project: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub category: String,
    pub licence: String,
    /// The author's account.
    pub author: String,
    pub handle: String,
    pub created: u64,
    pub downloads: i64,
    pub remixes: i64,
    /// Images besides the thumbnail (`ord` 1…).
    pub images: u32,
    /// The pictures uploaded with it, its thumbnail the first (0 for a
    /// seeded one, whose pictures are made here; mitcad#2487).
    pub uploaded: u32,
    /// The 3D view (mitcad#2387): its blob's hash and size in the
    /// project's space, `ord` after the images.
    pub viewer: Option<(String, u64)>,
    /// The parts of subscriber libraries it names as used, which keep their
    /// own licence (mitcad#6093).
    pub subscriber_parts: Vec<Value>,
}

/// A fork made through the fake.
pub struct ForkRow {
    /// The publication's short id, or a draft's project id (mitcad#2360).
    pub publication: String,
    pub account: String,
    pub project: String,
    pub licence: String,
}

pub struct CommunityWorld {
    pub categories: Vec<String>,
    pub publications: Vec<PublicationRow>,
    pub forks: Vec<ForkRow>,
    /// Publications opened without a fork (mitcad#2983).
    pub opens: OpenWorld,
    /// A listing reaches at most this many results.
    pub max_page_depth: usize,
}

impl Default for CommunityWorld {
    fn default() -> Self {
        Self {
            categories: Vec::new(),
            publications: Vec::new(),
            forks: Vec::new(),
            opens: OpenWorld::default(),
            max_page_depth: 96,
        }
    }
}

/// The accepted licences with their names, what a remix may carry and the
/// rule in words.
fn licences() -> Vec<Value> {
    let licence = |id: &str,
                   name: &str,
                   attribution: bool,
                   share_alike: bool,
                   non_commercial: bool,
                   fork_to: &[&str],
                   rule: &str| {
        json!({"id": id, "name": name, "url": format!("https://spdx.org/licenses/{id}.html"),
               "attribution": attribution, "share_alike": share_alike,
               "non_commercial": non_commercial, "fork_to": fork_to, "rule": rule})
    };
    let all = [
        "CC0-1.0",
        "CC-BY-4.0",
        "CC-BY-SA-4.0",
        "CC-BY-NC-4.0",
        "CC-BY-NC-SA-4.0",
        "MIT",
        "Apache-2.0",
        "CERN-OHL-P-2.0",
        "CERN-OHL-W-2.0",
        "CERN-OHL-S-2.0",
    ];
    vec![
        licence(
            "CC0-1.0",
            "CC0 1.0",
            false,
            false,
            false,
            &all,
            "Anyone may copy, change and share it for any purpose, without credit.",
        ),
        licence(
            "CC-BY-4.0",
            "CC BY 4.0",
            true,
            false,
            false,
            &[
                "CC-BY-4.0",
                "CC-BY-SA-4.0",
                "CC-BY-NC-4.0",
                "CC-BY-NC-SA-4.0",
            ],
            "Anyone may copy, change and share it, also commercially, crediting the author.",
        ),
        licence(
            "CC-BY-SA-4.0",
            "CC BY-SA 4.0",
            true,
            true,
            false,
            &["CC-BY-SA-4.0"],
            "Anyone may copy, change and share it, crediting the author; changes keep this licence.",
        ),
        licence(
            "CC-BY-NC-4.0",
            "CC BY-NC 4.0",
            true,
            false,
            true,
            &["CC-BY-NC-4.0", "CC-BY-NC-SA-4.0"],
            "Anyone may copy, change and share it, crediting the author, but not commercially.",
        ),
        licence(
            "CC-BY-NC-SA-4.0",
            "CC BY-NC-SA 4.0",
            true,
            true,
            true,
            &["CC-BY-NC-SA-4.0"],
            "Anyone may copy, change and share it, crediting the author, not commercially; changes keep this licence.",
        ),
        licence(
            "MIT",
            "MIT",
            true,
            false,
            false,
            &["MIT", "Apache-2.0"],
            "Anyone may use, change and share it, keeping the copyright notice.",
        ),
        licence(
            "Apache-2.0",
            "Apache 2.0",
            true,
            false,
            false,
            &["Apache-2.0"],
            "Anyone may use, change and share it, keeping the notices and stating the changes.",
        ),
        licence(
            "CERN-OHL-P-2.0",
            "CERN OHL-P 2.0",
            true,
            false,
            false,
            &["CERN-OHL-P-2.0", "CERN-OHL-W-2.0", "CERN-OHL-S-2.0"],
            "Anyone may make, change and share the hardware, keeping the notices.",
        ),
        licence(
            "CERN-OHL-W-2.0",
            "CERN OHL-W 2.0",
            true,
            true,
            false,
            &["CERN-OHL-W-2.0", "CERN-OHL-S-2.0"],
            "Anyone may make, change and share the hardware; changes to it keep this licence.",
        ),
        licence(
            "CERN-OHL-S-2.0",
            "CERN OHL-S 2.0",
            true,
            true,
            false,
            &["CERN-OHL-S-2.0"],
            "Anyone may make, change and share the hardware; whatever is made from it keeps this licence.",
        ),
    ]
}

/// What a listing of the gallery asks (`GET /publications`, `GET
/// /projects`): the text, the category, the tags (each normalized as the
/// service keeps them, every one must match), the page.
struct Listing {
    text: String,
    category: String,
    tags: Vec<String>,
    limit: usize,
    offset: usize,
}

impl Listing {
    /// The request's listing, or the service's refusal of it.
    fn read(request: &Request) -> Result<Self, Response> {
        let bad = |message: &str| Response::error(400, "bad_request", message, None);
        let q = &request.query;
        let text = q
            .get("q")
            .map(|t| t.trim().to_lowercase())
            .unwrap_or_default();
        if text.chars().count() > 200 {
            return Err(bad("The search is too long."));
        }
        let sent = request.query_all("tag");
        if sent.len() > 5 {
            return Err(bad("At most five tags."));
        }
        let limit = q
            .get("limit")
            .and_then(|l| l.parse::<usize>().ok())
            .unwrap_or(24);
        if !(1..=48).contains(&limit) {
            return Err(bad("The page size is not valid."));
        }
        let offset = match q.get("cursor") {
            Some(cursor) => cursor.parse::<usize>().map_err(|_| bad("Not a cursor."))?,
            None => 0,
        };
        Ok(Self {
            text,
            category: q.get("category").cloned().unwrap_or_default(),
            tags: World::normalized_tags(sent.iter().map(String::as_str)),
            limit,
            offset,
        })
    }

    /// The full text is in one of `fields` (always without a text).
    fn matches(&self, fields: &[&str]) -> bool {
        self.text.is_empty()
            || fields
                .iter()
                .any(|field| field.to_lowercase().contains(&self.text))
    }

    /// The full text is in one of `tags` (never without a text).
    fn matches_tag(&self, tags: &[String]) -> bool {
        !self.text.is_empty() && tags.iter().any(|t| t.to_lowercase().contains(&self.text))
    }

    /// The page of `cards` (all that match, in order) by the offset, at
    /// most `depth` deep.
    fn page(&self, cards: Vec<Value>, depth: usize) -> Response {
        let total = cards.len();
        let end = (self.offset + self.limit).min(total).min(depth);
        let items: Vec<Value> = cards
            .into_iter()
            .skip(self.offset)
            .take(end.saturating_sub(self.offset))
            .collect();
        let next = (end < total && end < depth).then(|| end.to_string());
        Response::json(
            200,
            &json!({"items": items, "total": total, "next_cursor": next}),
        )
    }
}

/// The licences a remix of `licence` may carry (empty: none, or unknown).
fn fork_to(licence: &str) -> Vec<String> {
    licences()
        .iter()
        .find(|l| l["id"] == licence)
        .and_then(|l| l["fork_to"].as_array())
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The CRC-32 of PNG's chunks.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// A PNG picture (RGB) of `width` × `height`: a gradient in a colour of
/// its own for `seed`, so that pictures tell apart.
pub fn picture(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let hue = [
        (70u32, 130u32, 180u32),
        (200, 120, 60),
        (90, 160, 90),
        (150, 100, 170),
        (180, 160, 60),
    ][(seed % 5) as usize];
    let mut raw = Vec::with_capacity(((width * 3 + 1) * height) as usize);
    for y in 0..height {
        raw.push(0); // no filter
        for x in 0..width {
            let shade = 60 + (x * 120 / width.max(1)) + (y * 60 / height.max(1));
            for channel in [hue.0, hue.1, hue.2] {
                raw.push(((channel * shade) / 240).min(255) as u8);
            }
        }
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut typed = kind.to_vec();
        typed.extend_from_slice(data);
        png.extend_from_slice(&typed);
        png.extend_from_slice(&crc32(&typed).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(
        b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6),
    );
    chunk(b"IEND", &[]);
    png
}

impl World {
    /// Publishes `project` (its designs) in the gallery; its short id.
    #[allow(clippy::too_many_arguments)]
    pub fn add_publication(
        &mut self,
        project: &str,
        author: &str,
        title: &str,
        description: &str,
        category: &str,
        tags: &[&str],
        licence: &str,
    ) -> String {
        let id = self.id();
        let short_id = format!("p{}", self.community.publications.len() + 1);
        let handle = self
            .accounts
            .iter()
            .find(|a| a.id == author)
            .map(|a| a.name.to_lowercase().replace(' ', "-"))
            .unwrap_or_default();
        if !self.community.categories.iter().any(|c| c == category) {
            self.community.categories.push(category.to_owned());
        }
        self.resources
            .get_mut(project)
            .expect("the project exists")
            .licence = Some(licence.to_owned());
        let created = now() - 3600 * (10 - self.community.publications.len() as u64 % 10);
        self.community.publications.push(PublicationRow {
            id,
            short_id: short_id.clone(),
            project: project.to_owned(),
            title: title.to_owned(),
            description: description.to_owned(),
            // As the service keeps them ("hex key" is "hex-key").
            tags: World::normalized_tags(tags.iter().copied()),
            category: category.to_owned(),
            licence: licence.to_owned(),
            author: author.to_owned(),
            handle,
            created,
            downloads: 0,
            remixes: 0,
            images: 1,
            uploaded: 0,
            viewer: None,
            subscriber_parts: Vec::new(),
        });
        short_id
    }

    pub(super) fn publication_index(&self, reference: &str) -> Option<usize> {
        self.community
            .publications
            .iter()
            .position(|p| p.id == reference || p.short_id == reference)
    }

    /// A publication's design files (its project's files but the marker).
    pub(super) fn publication_files(&self, project: &str) -> Vec<String> {
        self.resources
            .values()
            .filter(|r| r.kind == "file" && r.parent.as_deref() == Some(project))
            .map(|r| r.id.clone())
            .collect()
    }

    fn file_url(&self, short_id: &str, ord: u32) -> String {
        format!(
            "{}/api/v1/publications/{short_id}/files/{ord}",
            self.public_url
        )
    }

    /// A draft's thumbnail (mitcad#3997): the project's preview picture,
    /// which MitCad writes with each save, by the newest save's version.
    fn preview_url(&self, project: &str, version: &str) -> String {
        let v: String = version.chars().take(8).collect();
        format!(
            "{}/api/v1/projects/{project}/preview?v={v}&size=thumb",
            self.public_url
        )
    }

    fn card_json(&self, p: &PublicationRow) -> Value {
        let summary: String = p.description.chars().take(140).collect();
        json!({"id": p.id, "short_id": p.short_id, "title": p.title, "licence": p.licence,
               "category": p.category, "tags": p.tags, "created_at": utc_text(p.created),
               "downloads": p.downloads, "remixes": p.remixes,
               "author": {"handle": p.handle, "name": self.name_of(&p.author)},
               "thumbnail_url": self.file_url(&p.short_id, 0), "summary": summary})
    }

    fn publication_json(&self, p: &PublicationRow) -> Value {
        let mut files = vec![json!({"ord": 0, "kind": "thumb", "name": "thumbnail.png",
                                    "media_type": "image/png", "size": picture(96, 64, 0).len(),
                                    "width": 96, "height": 64, "url": self.file_url(&p.short_id, 0)})];
        for ord in 1..=p.images {
            files.push(
                json!({"ord": ord, "kind": "image", "name": format!("image-{ord}.png"),
                              "media_type": "image/png", "size": picture(240, 160, ord).len(),
                              "width": 240, "height": 160, "url": self.file_url(&p.short_id, ord)}),
            );
        }
        if let Some((_, size)) = &p.viewer {
            let ord = p.images + 1;
            files.push(json!({"ord": ord, "kind": "viewer", "name": "view.glb",
                              "media_type": "model/gltf-binary", "size": size,
                              "url": self.file_url(&p.short_id, ord)}));
        }
        let designs: Vec<Value> = self
            .publication_files(&p.project)
            .iter()
            .filter(|f| !self.resources[*f].name.starts_with(".mitcad/"))
            .filter_map(|f| {
                let v = self.versions.get(f)?.last()?;
                Some(json!({"file_id": f, "path": self.resources[f].name, "version_id": v.id,
                            "number": v.number, "size": v.content.1, "saved_at": utc_text(v.created),
                            "tags": self.tags.get(f).cloned().unwrap_or_default()}))
            })
            .collect();
        let project_name = self
            .resources
            .get(&p.project)
            .map_or_else(String::new, |r| r.name.clone());
        let author = self.name_of(&p.author);
        let html = format!("<p>{}</p>", p.description.replace('<', "&lt;"));
        json!({"id": p.id, "short_id": p.short_id,
               "url": format!("{}/m/{}", self.public_url, p.short_id),
               "project_id": p.project, "project_name": project_name, "title": p.title,
               "description": p.description, "description_html": html, "tags": p.tags,
               "category": p.category, "licence": p.licence, "made_with": "MitCad",
               "created_at": utc_text(p.created), "current": self.is_current(p),
               "hidden": false,
               "downloads": p.downloads, "remixes": p.remixes,
               "author": {"handle": p.handle, "name": author}, "files": files, "designs": designs,
               "attribution": [], "attribution_line": format!("{} by {author} ({})", p.title, p.licence),
               "forked_from": null, "subscriber_parts": p.subscriber_parts,
               "publications": self.publication_summaries(&p.project)})
    }

    /// The project's publications, newest first.
    fn project_publications(&self, project: &str) -> Vec<&PublicationRow> {
        let mut rows: Vec<(usize, &PublicationRow)> = self
            .community
            .publications
            .iter()
            .enumerate()
            .filter(|(_, p)| p.project == project)
            .collect();
        rows.sort_by(|(i, a), (j, b)| b.created.cmp(&a.created).then(j.cmp(i)));
        rows.into_iter().map(|(_, p)| p).collect()
    }

    /// Whether `p` is its project's newest publication (the current one,
    /// the only one the gallery lists).
    fn is_current(&self, p: &PublicationRow) -> bool {
        self.project_publications(&p.project)
            .first()
            .is_some_and(|newest| newest.id == p.id)
    }

    /// The project's design files: its files but the project's own store.
    fn design_files(&self, project: &str) -> Vec<String> {
        self.publication_files(project)
            .into_iter()
            .filter(|f| !self.resources[f].name.starts_with(".mitcad/"))
            .collect()
    }

    /// `PublicationSummary` of each of the project's publications, newest
    /// first (with its page's `url`).
    fn publication_summaries(&self, project: &str) -> Vec<Value> {
        let designs = self.design_files(project).len();
        self.project_publications(project)
            .iter()
            .enumerate()
            .map(|(n, p)| {
                json!({"id": p.id, "short_id": p.short_id, "title": p.title,
                       "licence": p.licence, "created_at": utc_text(p.created),
                       "current": n == 0, "designs": designs,
                       "url": format!("{}/m/{}", self.public_url, p.short_id)})
            })
            .collect()
    }

    /// The gallery's public calls; None for other paths.
    pub(super) fn community_public(
        &mut self,
        request: &Request,
        parts: &[&str],
    ) -> Option<Response> {
        let not_found = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            )
        };
        let response = match (request.method.as_str(), parts) {
            ("GET", ["community"]) => Response::json(
                200,
                &json!({"categories": self.community.categories, "licences": licences(),
                        "subscriptions": self.libraries.subscriptions_on}),
            ),
            ("GET", ["publications"]) => self.search_publications(request),
            ("GET", ["projects"]) => self.explore_projects(request),
            ("GET", ["tags"]) => {
                let q = request.query.get("q").cloned().unwrap_or_default();
                let limit = request
                    .query
                    .get("limit")
                    .and_then(|l| l.parse::<usize>().ok())
                    .unwrap_or(20)
                    .clamp(1, 50);
                Response::json(200, &json!(World::suggested_tags(self, &q, limit)))
            }
            ("GET", ["publications", reference]) => match self.publication_index(reference) {
                Some(i) => {
                    Response::json(200, &self.publication_json(&self.community.publications[i]))
                }
                None => not_found(),
            },
            ("GET", ["projects", project, "public"]) => {
                let me = self.caller(request);
                self.public_project(me.as_deref(), project)
            }
            // A project's preview picture (mitcad#3997): every saved
            // project of a personal space has one here.
            ("GET", ["projects", project, "preview"]) => {
                let public = self
                    .resources
                    .get(*project)
                    .is_some_and(|r| r.kind == "project" && !self.private.contains(&r.id));
                if public && !self.design_files(project).is_empty() {
                    Response::bytes(picture(96, 72, 9))
                } else {
                    not_found()
                }
            }
            ("GET", ["publications", reference, "files", ord]) => {
                let ord: Option<u32> = ord.parse().ok();
                match (self.publication_index(reference), ord) {
                    (Some(_), Some(0)) => Response::bytes(picture(96, 64, 0)),
                    (Some(i), Some(ord)) if ord <= self.community.publications[i].images => {
                        Response::bytes(picture(240, 160, ord))
                    }
                    (Some(i), Some(ord)) if ord == self.community.publications[i].images + 1 => {
                        let p = &self.community.publications[i];
                        let space = self.resources.get(&p.project).map(|r| r.space.clone());
                        let viewer = p.viewer.as_ref().zip(space).and_then(|((sha, _), space)| {
                            self.blobs.get(&(space, sha.clone())).cloned()
                        });
                        viewer.map_or_else(not_found, Response::bytes)
                    }
                    _ => not_found(),
                }
            }
            // Open without an account or a fork (mitcad#2983).
            ("POST", ["publications", reference, "downloads"]) => {
                self.request_open(request, reference)
            }
            ("GET", ["downloads", token]) => self.open_download(token),
            _ => return None,
        };
        Some(response)
    }

    fn search_publications(&self, request: &Request) -> Response {
        let listing = match Listing::read(request) {
            Ok(listing) => listing,
            Err(refused) => return refused,
        };
        let mut found: Vec<&PublicationRow> = self
            .community
            .publications
            .iter()
            // A deleted project's publications are not listed.
            .filter(|p| self.resources.contains_key(&p.project))
            .filter(|p| self.is_current(p))
            .filter(|p| listing.category.is_empty() || p.category == listing.category)
            .filter(|p| listing.tags.iter().all(|tag| p.tags.contains(tag)))
            .filter(|p| {
                listing.matches(&[
                    p.title.as_str(),
                    p.category.as_str(),
                    p.description.as_str(),
                ]) || listing.matches_tag(&p.tags)
            })
            .collect();
        // Newest first.
        found.sort_by(|a, b| b.created.cmp(&a.created).then(a.short_id.cmp(&b.short_id)));
        let cards: Vec<Value> = found.iter().map(|p| self.card_json(p)).collect();
        listing.page(cards, self.community.max_page_depth)
    }

    /// `GET /projects` (the service's v0.7, mitcad-cloud#54): Explore over
    /// projects, flat. Every project of a personal space that is not
    /// private, from its first save: published with a publication, else a
    /// draft (listed with `include_drafts`). Its current publication fills
    /// what the project lacks (title, category, description); the newest
    /// save first.
    fn explore_projects(&self, request: &Request) -> Response {
        let listing = match Listing::read(request) {
            Ok(listing) => listing,
            Err(refused) => return refused,
        };
        let drafts = request
            .query
            .get("include_drafts")
            .is_some_and(|d| d == "true");
        let owner = request.query.get("owner").cloned().unwrap_or_default();
        let personal: Vec<&str> = self
            .spaces
            .iter()
            .filter(|s| s.kind == "personal")
            .map(|s| s.id.as_str())
            .collect();
        let mut found: Vec<(u64, Value)> = Vec::new();
        for res in self.resources.values() {
            if res.kind != "project"
                || !personal.contains(&res.space.as_str())
                || self.private.contains(&res.id)
            {
                continue;
            }
            // From its first save.
            let Some((saved, newest)) = self
                .design_files(&res.id)
                .iter()
                .filter_map(|f| {
                    self.versions
                        .get(f)?
                        .last()
                        .map(|v| (v.created, v.id.clone()))
                })
                .max()
            else {
                continue;
            };
            let current = self.project_publications(&res.id).first().copied();
            if current.is_none() && !drafts {
                continue;
            }
            let maker = self.accounts.iter().find(|a| a.personal_space == res.space);
            let handle =
                maker.map_or_else(String::new, |a| a.name.to_lowercase().replace(' ', "-"));
            if !owner.is_empty() && owner != handle {
                continue;
            }
            let own_tags = self.tags.get(&res.id).cloned().unwrap_or_default();
            let tags = match current {
                Some(p) if own_tags.is_empty() => p.tags.clone(),
                _ => own_tags,
            };
            let title = current.map_or_else(|| res.name.clone(), |p| p.title.clone());
            let category = current.map_or_else(String::new, |p| p.category.clone());
            let description = current.map_or_else(String::new, |p| p.description.clone());
            if (!listing.category.is_empty() && category != listing.category)
                || !listing.tags.iter().all(|tag| tags.contains(tag))
                || !(listing.matches(&[
                    res.name.as_str(),
                    title.as_str(),
                    category.as_str(),
                    description.as_str(),
                ]) || listing.matches_tag(&tags))
            {
                continue;
            }
            let summary: String = description.chars().take(140).collect();
            found.push((
                saved,
                json!({"id": res.id, "name": res.name, "title": title,
                       "state": if current.is_some() { "published" } else { "draft" },
                       "licence": res.licence, "category": category, "tags": tags,
                       "updated_at": utc_text(saved),
                       "published_at": current.map(|p| utc_text(p.created)),
                       "publication_short_id": current.map(|p| p.short_id.clone()),
                       "owner": {"handle": handle,
                                 "name": maker.map_or_else(String::new, |a| a.name.clone())},
                       "thumbnail_url": current.map_or_else(
                           || self.preview_url(&res.id, &newest),
                           |p| self.file_url(&p.short_id, 0)),
                       "summary": summary, "likes": 0,
                       "remixes": current.map_or(0, |p| p.remixes),
                       "downloads": current.map_or(0, |p| p.downloads)}),
            ));
        }
        // The newest save first.
        found.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1["id"].as_str().cmp(&b.1["id"].as_str()))
        });
        let cards: Vec<Value> = found.into_iter().map(|(_, card)| card).collect();
        listing.page(cards, self.community.max_page_depth)
    }

    /// `POST /publications/{ref}/fork` for the signed-in account `me`.
    pub(super) fn fork_publication(&mut self, me: &str, reference: &str, body: &Value) -> Response {
        let Some(index) = self.publication_index(reference) else {
            return Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            );
        };
        let (source, original, title, author, short_id) = {
            let p = &self.community.publications[index];
            (
                p.project.clone(),
                p.licence.clone(),
                p.title.clone(),
                p.author.clone(),
                p.short_id.clone(),
            )
        };
        let licence = body["licence"]
            .as_str()
            .map_or_else(|| original.clone(), str::to_owned);
        if !fork_to(&original).contains(&licence) {
            return Response::error(
                400,
                "licence_not_allowed",
                "The original's licence does not allow that licence for a remix.",
                None,
            );
        }
        let Some(personal) = self
            .accounts
            .iter()
            .find(|a| a.id == me)
            .map(|a| a.personal_space.clone())
        else {
            return Response::error(401, "unauthorized", "Sign in to MitCad Cloud.", None);
        };
        let parent = body["parent_id"].as_str().map_or(personal, str::to_owned);
        if !self.resources.contains_key(&parent)
            || !self
                .role(me, &parent)
                .is_some_and(crate::types::Role::can_edit)
        {
            return Response::error(
                403,
                "forbidden",
                "You do not have the right for this.",
                None,
            );
        }
        let author_name = self.name_of(&author);
        let url = format!("{}/m/{short_id}", self.public_url);
        let attribution = json!([{"title": title, "authors": [author_name], "licence": original,
                                  "project_id": source, "url": url}]);
        let text = format!("{title} by {author_name}, {original}: {url}\n");
        // Insert from Community (mitcad#2360): an earlier fork of the same
        // publication by the caller in the same place is answered again.
        if body["reuse"].as_bool() == Some(true)
            && let Some(earlier) = self.earlier_fork(me, &short_id, &parent)
        {
            return self.fork_answer(me, &earlier, &attribution, &text, true);
        }
        let base = body["name"].as_str().map_or_else(
            || {
                self.resources
                    .get(&source)
                    .map_or_else(|| title.clone(), |r| r.name.clone())
            },
            str::to_owned,
        );
        let mut name = base.clone();
        let mut n = 2;
        while self
            .resources
            .values()
            .any(|r| r.parent.as_deref() == Some(parent.as_str()) && r.name == name)
        {
            name = format!("{base} ({n})");
            n += 1;
        }
        let project = self.add_resource(&parent, "project", &name);
        self.resources.get_mut(&project).expect("added").licence = Some(licence.clone());
        let source_space = self.resources[&source].space.clone();
        let mut files = Vec::new();
        for file in self.publication_files(&source) {
            let Some(version) = self.versions.get(&file).and_then(|v| v.last()) else {
                continue;
            };
            let content = self
                .blobs
                .get(&(source_space.clone(), version.content.0.clone()))
                .cloned()
                .unwrap_or_default();
            let refs: Vec<Vec<u8>> = version
                .refs
                .iter()
                .filter_map(|(sha, _)| {
                    self.blobs
                        .get(&(source_space.clone(), sha.clone()))
                        .cloned()
                })
                .collect();
            let path = self.resources[&file].name.clone();
            let copy = self.add_resource(&project, "file", &path);
            let version_id = self.put_version(&copy, me, &content, &refs);
            files.push(
                json!({"file_id": copy, "version_id": version_id, "path": path,
                              "size": content.len()}),
            );
        }
        self.community.publications[index].remixes += 1;
        self.community.forks.push(ForkRow {
            publication: short_id.clone(),
            account: me.to_owned(),
            project: project.clone(),
            licence: licence.clone(),
        });
        Response::json(
            201,
            &json!({"project": self.resource_json(me, &project), "files": files,
                    "attribution": attribution, "attribution_text": text, "reused": false}),
        )
    }

    /// The caller's earlier fork of `original` (a publication's short id,
    /// or a draft's project id) in `parent`, if any (mitcad#2360).
    fn earlier_fork(&self, me: &str, original: &str, parent: &str) -> Option<String> {
        self.community
            .forks
            .iter()
            .find(|f| {
                f.publication == original
                    && f.account == me
                    && self
                        .resources
                        .get(&f.project)
                        .is_some_and(|r| r.parent.as_deref() == Some(parent))
            })
            .map(|f| f.project.clone())
    }

    /// A reused fork's answer (200, `reused`): its files at their newest
    /// versions.
    fn fork_answer(
        &self,
        me: &str,
        project: &str,
        attribution: &Value,
        text: &str,
        reused: bool,
    ) -> Response {
        let files: Vec<Value> = self
            .publication_files(project)
            .iter()
            .filter_map(|file| {
                let version = self.versions.get(file)?.last()?;
                Some(json!({"file_id": file, "version_id": version.id,
                            "path": self.resources[file].name, "size": version.content.1}))
            })
            .collect();
        Response::json(
            if reused { 200 } else { 201 },
            &json!({"project": self.resource_json(me, project), "files": files,
                    "attribution": attribution, "attribution_text": text, "reused": reused}),
        )
    }

    /// `POST /projects/{id}/fork` (`forkProject`, mitcad-cloud#54) for the
    /// signed-in account `me`: a project without a publication (a draft)
    /// forked from its newest saved files, under its licence's rule; with
    /// `reuse` the caller's earlier fork of it in the same place
    /// (mitcad#2360). The fork is a copy here, as `fork_publication`'s.
    pub(super) fn fork_project(&mut self, me: &str, source: &str, body: &Value) -> Response {
        let Some(res) = self
            .resources
            .get(source)
            .filter(|r| r.kind == "project" && !self.private.contains(source))
        else {
            return Self::publication_not_found();
        };
        let original = res.licence.clone().unwrap_or_default();
        let source_name = res.name.clone();
        let owner = self
            .accounts
            .iter()
            .find(|a| a.personal_space == res.space)
            .map(|a| a.id.clone())
            .unwrap_or_default();
        let licence = body["licence"]
            .as_str()
            .map_or_else(|| original.clone(), str::to_owned);
        if !fork_to(&original).contains(&licence) {
            return Response::error(
                400,
                "licence_not_allowed",
                "The original's licence does not allow that licence for a remix.",
                None,
            );
        }
        let Some(personal) = self
            .accounts
            .iter()
            .find(|a| a.id == me)
            .map(|a| a.personal_space.clone())
        else {
            return Response::error(401, "unauthorized", "Sign in to MitCad Cloud.", None);
        };
        let parent = body["parent_id"].as_str().map_or(personal, str::to_owned);
        if !self.resources.contains_key(&parent)
            || !self.role(me, &parent).is_some_and(Role::can_edit)
        {
            return Response::error(
                403,
                "forbidden",
                "You do not have the right for this.",
                None,
            );
        }
        let author_name = self.name_of(&owner);
        let url = format!("{}/p/{source}", self.public_url);
        let attribution = json!([{"title": source_name, "authors": [author_name],
                                  "licence": original, "project_id": source, "url": url}]);
        let text = format!("{source_name} by {author_name}, {original}: {url}\n");
        if body["reuse"].as_bool() == Some(true)
            && let Some(earlier) = self.earlier_fork(me, source, &parent)
        {
            return self.fork_answer(me, &earlier, &attribution, &text, true);
        }
        let mut name = source_name.clone();
        let mut n = 2;
        while self
            .resources
            .values()
            .any(|r| r.parent.as_deref() == Some(parent.as_str()) && r.name == name)
        {
            name = format!("{source_name} ({n})");
            n += 1;
        }
        let project = self.add_resource(&parent, "project", &name);
        self.resources.get_mut(&project).expect("added").licence = Some(licence.clone());
        let source_space = self.resources[source].space.clone();
        for file in self.publication_files(source) {
            let Some(version) = self.versions.get(&file).and_then(|v| v.last()) else {
                continue;
            };
            let content = self
                .blobs
                .get(&(source_space.clone(), version.content.0.clone()))
                .cloned()
                .unwrap_or_default();
            let path = self.resources[&file].name.clone();
            let copy = self.add_resource(&project, "file", &path);
            self.put_version(&copy, me, &content, &[]);
        }
        self.community.forks.push(ForkRow {
            publication: source.to_owned(),
            account: me.to_owned(),
            project: project.clone(),
            licence,
        });
        self.fork_answer(me, &project, &attribution, &text, false)
    }

    /// `GET /projects/{id}/public`: a project's public page, for anyone
    /// when it is not private, else for those who may read it; its
    /// publications newest first.
    fn public_project(&self, me: Option<&str>, project: &str) -> Response {
        let Some(res) = self.resources.get(project).filter(|r| r.kind == "project") else {
            return Self::publication_not_found();
        };
        let role = me.and_then(|me| self.role(me, project));
        let private = self.private.contains(project);
        if private && role.is_none() {
            return Self::publication_not_found();
        }
        let readable = !private || role.is_some_and(Role::can_read);
        let designs = self.design_files(project);
        let files: Vec<Value> = designs
            .iter()
            .filter(|_| readable)
            .filter_map(|f| {
                let v = self.versions.get(f)?.last()?;
                Some(
                    json!({"file_id": f, "path": self.resources[f].name, "version_id": v.id,
                            "number": v.number, "size": v.content.1,
                            "saved_at": utc_text(v.created),
                            "tags": self.tags.get(f).cloned().unwrap_or_default()}),
                )
            })
            .collect();
        let version_count: usize = designs
            .iter()
            .map(|f| self.versions.get(f).map_or(0, Vec::len))
            .sum();
        let newest = designs
            .iter()
            .filter_map(|f| self.versions.get(f)?.last().map(|v| v.created))
            .max();
        let maker =
            |name: &str| json!({"handle": name.to_lowercase().replace(' ', "-"), "name": name});
        let owner = match self.accounts.iter().find(|a| a.personal_space == res.space) {
            Some(account) => maker(&account.name),
            None => self
                .spaces
                .iter()
                .find(|s| s.id == res.space)
                .map_or_else(|| maker(""), |space| maker(&space.name)),
        };
        let publications = self.publication_summaries(project);
        let current = publications.first().map(|p| p["short_id"].clone());
        // Draft from its first save; published by its first publication
        // (mitcad-cloud#54). The page's description, else the current
        // publication's (mitcad-cloud#55).
        let rows = self.project_publications(project);
        let newest_row = rows.first();
        let first_row = rows.last();
        let state = if newest_row.is_some() {
            "published"
        } else {
            "draft"
        };
        let page_description = self.descriptions.get(project).cloned().unwrap_or_default();
        let description = if page_description.is_empty() {
            newest_row.map_or_else(String::new, |p| p.description.clone())
        } else {
            page_description.clone()
        };
        let title = newest_row.map_or_else(|| res.name.clone(), |p| p.title.clone());
        let category = newest_row.map_or_else(String::new, |p| p.category.clone());
        let html = format!("<p>{}</p>", description.replace('<', "&lt;"));
        Response::json(
            200,
            &json!({"id": project, "name": res.name, "licence": res.licence,
                    "tags": self.tags.get(project).cloned().unwrap_or_default(),
                    "owner": owner, "public": !private, "readable": readable, "access": role,
                    "files": files, "version_count": version_count,
                    "newest_at": newest.map(utc_text), "publications": publications,
                    "current_short_id": current, "attribution": [], "hidden": false,
                    "community": true, "state": state,
                    "published_at": first_row.map(|p| utc_text(p.created)),
                    "title": title, "description": description, "description_html": html,
                    "category": category, "page_title": "",
                    "page_description": page_description, "preview_url": null,
                    "thumbnail_url": null, "pictures": []}),
        )
    }

    pub(super) fn publication_not_found() -> Response {
        Response::error(
            404,
            "not_found",
            "It does not exist, or you cannot see it.",
            None,
        )
    }

    /// `POST /projects/{id}/publications` for the signed-in account `me`
    /// (mitcad#2363): a project's Manager publishes it with the derived
    /// files uploaded into its space (the first image is the thumbnail).
    pub(super) fn create_publication(&mut self, me: &str, project: &str, body: &Value) -> Response {
        let bad = |message: &str| Response::error(400, "bad_request", message, None);
        let is_project = self
            .resources
            .get(project)
            .is_some_and(|r| r.kind == "project");
        let role = self.role(me, project);
        if !is_project || role.is_none() {
            return Self::publication_not_found();
        }
        if !role.is_some_and(Role::can_manage) {
            return Response::error(
                403,
                "forbidden",
                "Only a project's Manager may publish it.",
                None,
            );
        }
        let field = |name: &str| {
            body[name]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let Some(title) = field("title").filter(|t| t.chars().count() <= 200) else {
            return bad("A publication needs a title of at most 200 characters.");
        };
        let Some(category) = field("category") else {
            return bad("A publication needs a category.");
        };
        if !self.community.categories.contains(&category) {
            return bad("That is not a category of the gallery.");
        }
        let Some(licence) = field("licence") else {
            return bad("A publication needs a licence.");
        };
        if !licences().iter().any(|l| l["id"] == licence.as_str()) {
            return bad("MitCad Cloud does not take that licence.");
        }
        let tags = match body["tags"].as_array() {
            Some(sent) if sent.len() > 12 => return bad("A publication takes at most 12 tags."),
            Some(sent) => World::normalized_tags(sent.iter().filter_map(Value::as_str)),
            None => self.tags.get(project).cloned().unwrap_or_default(),
        };
        let designs = self.design_files(project);
        if let Some(files) = body["files"].as_array()
            && files
                .iter()
                .any(|f| !f.as_str().is_some_and(|f| designs.iter().any(|d| d == f)))
        {
            return bad("A design is not in the project.");
        }
        let space = self.resources[project].space.clone();
        let mut images = 0u32;
        let mut viewer: Option<(String, u64)> = None;
        for derived in body["derived"].as_array().into_iter().flatten() {
            let kind = derived["kind"].as_str().unwrap_or_default();
            let name = derived["name"].as_str().unwrap_or_default();
            if !matches!(kind, "image" | "viewer" | "download")
                || name.is_empty()
                || name.chars().count() > 120
            {
                return bad("A derived file is not valid.");
            }
            let sha = derived["sha256"].as_str().unwrap_or_default().to_owned();
            let Some(data) = self.blobs.get(&(space.clone(), sha.clone())) else {
                return bad("A derived file was not uploaded.");
            };
            match kind {
                "image" => images += 1,
                // One binary glTF 2.0 file (the service's checkGLB: the
                // header's magic, version and length).
                "viewer" => {
                    if viewer.is_some() {
                        return bad("A publication has one 3D view file.");
                    }
                    let header_length = data
                        .get(8..12)
                        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
                    if !data.starts_with(b"glTF")
                        || data.get(4..8) != Some(&2u32.to_le_bytes()[..])
                        || header_length != Some(data.len())
                    {
                        return bad("The 3D view is not a binary glTF 2.0 file.");
                    }
                    viewer = Some((sha, data.len() as u64));
                }
                _ => {}
            }
        }
        // Without its own description: the project's (mitcad-cloud#55).
        let description = match body["description"].as_str().map(str::trim) {
            Some(own) if !own.is_empty() => own.to_owned(),
            _ => self.descriptions.get(project).cloned().unwrap_or_default(),
        };
        let handle = self
            .accounts
            .iter()
            .find(|a| a.id == me)
            .map(|a| a.name.to_lowercase().replace(' ', "-"))
            .unwrap_or_default();
        let subscriber_parts = self.subscriber_parts(&body["library_uses"]);
        let id = self.id();
        let short_id = format!("p{}", self.community.publications.len() + 1);
        // The project's licence becomes the publication's.
        self.resources.get_mut(project).expect("checked").licence = Some(licence.clone());
        self.community.publications.push(PublicationRow {
            id,
            short_id,
            project: project.to_owned(),
            title,
            description,
            tags,
            category,
            licence,
            author: me.to_owned(),
            handle,
            created: now(),
            downloads: 0,
            remixes: 0,
            images: images.saturating_sub(1),
            uploaded: images,
            viewer,
            subscriber_parts,
        });
        let row = self.community.publications.last().expect("pushed");
        Response::json(201, &self.publication_json(row))
    }

    /// The test script's control `/fake/community`: the publications and
    /// the forks.
    pub(super) fn community_control(&self, what: &str) -> Response {
        match what {
            "community" => {
                let publications: Vec<Value> = self
                    .community
                    .publications
                    .iter()
                    .map(|p| {
                        // The pictures uploaded with it and its project's
                        // path (mitcad#2487: a design published in one go).
                        json!({"short_id": p.short_id, "title": p.title, "remixes": p.remixes,
                               "description": p.description, "tags": p.tags,
                               "viewer": p.viewer.is_some(), "category": p.category,
                               "pictures": p.uploaded, "project": self.path(&p.project)})
                    })
                    .collect();
                let forks: Vec<Value> = self
                    .community
                    .forks
                    .iter()
                    .map(|f| {
                        json!({"publication": f.publication, "account": self.name_of(&f.account),
                               "project": self.path(&f.project), "licence": f.licence,
                               "files": self.publication_files(&f.project).len()})
                    })
                    .collect();
                Response::json(
                    200,
                    &json!({"publications": publications, "forks": forks,
                            "opens": self.community.opens.issued.len()}),
                )
            }
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}

/// The design of "Hex key holder": one body, a 40 x 20 x 10 mm block (a
/// design file of the first format, which MitCad still reads), so that a
/// linked insert has a body to show (mitcad#2360).
pub const HOLDER_DESIGN: &str = r#"{
  "format": "mitcad",
  "version": 1,
  "parameters": [
    { "name": "d1", "value": 40.0, "comment": "Sketch1 width" },
    { "name": "d2", "value": 20.0, "comment": "Sketch1 height" },
    { "name": "d3", "value": 10.0, "comment": "Extrude1 distance" }
  ],
  "features": [
    { "type": "sketch", "name": "Sketch1", "shapes": [
      { "type": "rectangle", "corner": [0.0, 0.0], "width": "d1", "height": "d2" }
    ] },
    { "type": "extrude", "name": "Extrude1", "sketch": "Sketch1", "profile": 0,
      "distance": "d3", "operation": "new_body" }
  ]
}
"#;

/// The world of the community's tests (`cloud test-server --scenario
/// community`): the seeded world and Cleo Example
/// (`cleo@example.invalid`), whose personal space holds five published
/// projects, each with one design: "Planetary gear set" (Mechanical, CC BY
/// 4.0), "Cable clip" (Household, CC0), "Bench vise jaw pads" (Tools, CC
/// BY-SA 4.0), "Hex key holder" (Tools, MIT; its design has a body,
/// [`HOLDER_DESIGN`]) and "Single-board computer
/// case" (Enclosures, CERN OHL-S 2.0), and the draft "Desk organizer"
/// (saved, not published, tagged `workshop` and `desk`). The tags `workshop`
/// (the vise jaw pads, the hex key holder) and `printable` (the case, the
/// gear set) are on two publications each. The sign-in approves Ada as
/// before. Ben's "Fixtures" of the seeded world, saved and never published,
/// is a draft too (`GET /projects` with `include_drafts`).
pub fn seeded_community() -> World {
    let mut world = super::seeded();
    let cleo = world.add_account("cleo@example.invalid", "Cleo Example");
    let space = world
        .accounts
        .iter()
        .find(|a| a.id == cleo)
        .map(|a| a.personal_space.clone())
        .expect("added");
    let design = mitcad_model::file::empty_design();
    let marker = b"{\"format\": \"mitcad-project\", \"version\": 1}\n";
    let published = [
        (
            "Planetary gears",
            "planetary-gear-set.mitcad",
            "Planetary gear set",
            "A planetary gear set with a sun, three planets and a ring gear, printable without supports.",
            "Mechanical",
            &["gears", "planetary", "transmission", "printable"][..],
            "CC-BY-4.0",
        ),
        (
            "Cable clip",
            "cable-clip.mitcad",
            "Cable clip",
            "A clip that holds a cable along the edge of a desk.",
            "Household",
            &["clip", "cable", "desk"][..],
            "CC0-1.0",
        ),
        (
            "Vise jaw pads",
            "vise-jaw-pads.mitcad",
            "Bench vise jaw pads",
            "Soft jaw pads for a bench vise that hold finished parts without marks.",
            "Tools",
            &["vise", "workshop"][..],
            "CC-BY-SA-4.0",
        ),
        (
            "Hex key holder",
            "hex-key-holder.mitcad",
            "Hex key holder",
            "A stand for a set of hex keys, from the smallest to the largest.",
            "Tools",
            &["hex key", "workshop", "organizer"][..],
            "MIT",
        ),
        (
            "Board case",
            "board-case.mitcad",
            "Single-board computer case",
            "A two-part case for a small single-board computer with vents and a snap fit.",
            "Enclosures",
            &["case", "electronics", "printable"][..],
            "CERN-OHL-S-2.0",
        ),
    ];
    for (project_name, file, title, description, category, tags, licence) in published {
        let project = world.add_resource(&space, "project", project_name);
        let id = world.add_resource(&project, "file", file);
        // Insert from Community's test inserts the holder (mitcad#2360): a
        // design with a body, which a link shows.
        let content = if file == "hex-key-holder.mitcad" {
            HOLDER_DESIGN
        } else {
            design.as_str()
        };
        world.put_version(&id, &cleo, content.as_bytes(), &[]);
        let marker_file = world.add_resource(&project, "file", ".mitcad/project.json");
        world.put_version(&marker_file, &cleo, marker, &[]);
        world.add_publication(&project, &cleo, title, description, category, tags, licence);
    }
    // A draft: saved, public under its licence, not published.
    let draft = world.add_resource(&space, "project", "Desk organizer");
    world.resources.get_mut(&draft).expect("added").licence = Some("CC-BY-4.0".to_owned());
    let id = world.add_resource(&draft, "file", "desk-organizer.mitcad");
    world.put_version(&id, &cleo, design.as_bytes(), &[]);
    world
        .tags
        .insert(draft, vec!["workshop".to_owned(), "desk".to_owned()]);
    world.log.clear();
    world
}

/// The community's world for MitCad links (mitcad#2403, `cloud test-server
/// --scenario links`): Ada edits the organization's Gearbox, whose
/// housing.mitcad Ben saved twice (the first version empty, the second
/// with a body), and Cleo's projects are public; her "Hex key holder" has a
/// second design, hex-key-tray.mitcad (with a body), for the link's panel
/// to choose (mitcad#2459). Cleo's tutorial course "Sketch basics"
/// (mitcad#2401, `world/tutorials.rs`) is published.
pub fn seeded_links() -> World {
    let mut world = seeded_community();
    let cleo = world
        .account_by_email("cleo@example.invalid")
        .map(|a| a.id.clone())
        .expect("seeded");
    super::tutorials::seed_course(&mut world, &cleo);
    let ben = world.accounts[1].id.clone();
    let housing = world
        .resources
        .values()
        .find(|r| r.kind == "file" && r.name == "housing.mitcad")
        .map(|r| r.id.clone())
        .expect("seeded");
    world.put_version(&housing, &ben, HOLDER_DESIGN.as_bytes(), &[]);
    let holder = world
        .resources
        .values()
        .find(|r| r.kind == "project" && r.name == "Hex key holder")
        .map(|r| r.id.clone())
        .expect("seeded");
    let tray = world.add_resource(&holder, "file", "hex-key-tray.mitcad");
    world.put_version(&tray, &cleo, HOLDER_DESIGN.as_bytes(), &[]);
    world.log.clear();
    world
}
