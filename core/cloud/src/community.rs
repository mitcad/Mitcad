// SPDX-License-Identifier: MIT
//! The community of MitCad Cloud (mitcad#2335): the gallery's categories
//! and licences, the search over the current publications, a publication's
//! page, its images and thumbnails, and the fork that copies one into the
//! user's own projects (`api/openapi.yaml`, tag `community`).
//!
//! The gallery is public: its calls go without a sign-in, or with the
//! account's access token when the user is signed in with one (the service
//! limits anonymous calls per address, an account's less). The app's own
//! identity (mitcad-cloud#36) browses as anonymous: its token's scopes are
//! the reports'. The fork needs an account: it makes a project in the
//! user's personal space, so it is refused here before anything is sent
//! when the session is not an account's.
//!
//! The JSON commands (`core/model-api/src/reference/documents.md`, "MitCad Cloud: the
//! community"): `community`, `publications`, `publication`,
//! `publication_file` and `publication_fork`; Insert from Community's
//! `publication_part` and Open's `publication_open` are
//! [`crate::community_parts`]'s (mitcad#2360, mitcad#2983).
//!
//! Every project of a personal space is in the community from its first
//! save, a draft or published (mitcad-cloud#54): Explore over projects
//! (`GET /projects`, `listPublicProjects`; the command `community_projects`)
//! lists the published ones unless it asks for the drafts too
//! (`include_drafts`), each card saying which (`state`) and naming its
//! current publication (`publication_short_id`) when it has one. A draft
//! has no publication: it is forked as a project (`POST
//! /projects/{id}/fork`, [`fork_project`]).

use std::path::Path;

use reqwest::Method;
use reqwest::blocking::Response;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, answer, client, encode, failure, network, segment};
use crate::session;
use crate::types::Resource;

/// The largest image or thumbnail downloaded.
pub const MAX_FILE: u64 = 32 << 20;
/// The longest search text the service takes.
pub const MAX_QUERY: usize = 200;
/// A page's most results (the service's maximum).
pub const MAX_LIMIT: u32 = 48;
/// A page's results when the command names none (the service's default).
pub const DEFAULT_LIMIT: u32 = 24;
/// The most tags a search narrows by (the service's maximum).
pub const MAX_TAGS: usize = 5;

/// A licence the gallery offers, with what a remix may carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LicenceInfo {
    /// The SPDX id.
    pub id: String,
    /// The short name for people ("CC BY 4.0").
    #[serde(default)]
    pub name: String,
    /// The licence's text.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub attribution: bool,
    #[serde(default)]
    pub share_alike: bool,
    #[serde(default)]
    pub non_commercial: bool,
    /// The licences a remix (a fork) may carry; empty: no remix.
    #[serde(default)]
    pub fork_to: Vec<String>,
    /// Why, in words.
    #[serde(default)]
    pub rule: String,
}

/// `GET /community`: the gallery's categories and the licences.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CommunityMeta {
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub licences: Vec<LicenceInfo>,
    /// The library subscriptions are on (mitcad#6093): the catalogue has
    /// Pro and Enterprise libraries to show.
    #[serde(default)]
    pub subscriptions: bool,
}

impl CommunityMeta {
    pub fn licence(&self, id: &str) -> Option<&LicenceInfo> {
        self.licences.iter().find(|licence| licence.id == id)
    }
}

/// A maker: the handle and the name people see.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Maker {
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub name: String,
}

/// A search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublicationCard {
    pub id: String,
    pub short_id: String,
    pub title: String,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub downloads: i64,
    #[serde(default)]
    pub remixes: i64,
    #[serde(default)]
    pub author: Maker,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    /// The start of the description in plain text.
    #[serde(default)]
    pub summary: String,
    /// The thumbnail's `ord` for `publication_file`, read from
    /// `thumbnail_url` when it is the publication's own file
    /// (`…/publications/<ref>/files/<ord>`); None: no thumbnail to fetch.
    #[serde(default)]
    pub thumbnail_ord: Option<u32>,
}

/// A project in Explore (`PublicProjectCard`, mitcad-cloud#52, #54).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectCard {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// The page's title, else the current publication's, else the name.
    #[serde(default)]
    pub title: String,
    /// `draft` or `published`.
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub licence: Option<String>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub published_at: Option<String>,
    /// Its current publication (None: a draft without one).
    #[serde(default)]
    pub publication_short_id: Option<String>,
    #[serde(default)]
    pub owner: Maker,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub likes: i64,
    #[serde(default)]
    pub remixes: i64,
    #[serde(default)]
    pub downloads: i64,
    /// As [`PublicationCard::thumbnail_ord`]: the thumbnail's `ord` when it
    /// is the current publication's own file.
    #[serde(default)]
    pub thumbnail_ord: Option<u32>,
    /// The thumbnail when it is not a publication's file (a draft's, which
    /// has no publication, mitcad#3997): the project's preview picture or a
    /// picture of its page, for `project_picture`; None otherwise.
    #[serde(default)]
    pub thumbnail_picture: Option<ProjectPicture>,
}

/// A picture of a project's page that is not a publication's file
/// (mitcad#3997): the preview picture MitCad writes with each save
/// (`…/projects/<id>/preview?v=<version>`) or one of the page's pictures
/// (`…/projects/<id>/pictures/<picture>`), read from a card's
/// `thumbnail_url` ([`project_picture`]) and fetched by the command
/// `project_picture`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectPicture {
    /// The project's id.
    pub project: String,
    /// The page's picture; empty: the preview picture.
    #[serde(default)]
    pub picture: String,
    /// The preview's version (its address's `v`), so that a newer preview
    /// is kept apart from an older one; empty when the address names none.
    #[serde(default)]
    pub version: String,
}

/// `GET /projects`: one page of Explore.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProjectListing {
    #[serde(default)]
    pub items: Vec<ProjectCard>,
    /// How many there are (0 when the service does not say).
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// `GET /publications`: one page of results.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicationPage {
    #[serde(default)]
    pub items: Vec<PublicationCard>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// An image, thumbnail, 3D view or download file of a publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublicationFile {
    pub ord: u32,
    /// `image`, `thumb`, `viewer` or `download`.
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub media_type: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub width: Option<i64>,
    #[serde(default)]
    pub height: Option<i64>,
    #[serde(default)]
    pub url: Option<String>,
}

/// A design of a publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub file_id: String,
    pub path: String,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub number: i64,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub saved_at: String,
}

/// An original a publication or a fork is made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttributionEntry {
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub url: String,
}

/// The project a fork's publication came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lineage {
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub author_handle: Option<String>,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub publication_short_id: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
}

/// One of a project's publications, by date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublicationSummary {
    pub id: String,
    pub short_id: String,
    pub title: String,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub current: bool,
    #[serde(default)]
    pub designs: i64,
}

/// `GET /publications/{ref}`: a publication's page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Publication {
    pub id: String,
    pub short_id: String,
    /// The model page's address, absolute (a path of the service's is made
    /// absolute with its address).
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub project_name: String,
    pub title: String,
    /// Markdown as written.
    #[serde(default)]
    pub description: String,
    /// Rendered and sanitised (links and text only).
    #[serde(default)]
    pub description_html: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub made_with: String,
    #[serde(default)]
    pub created_at: String,
    /// The project's current publication; only it has derived files.
    #[serde(default)]
    pub current: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub downloads: i64,
    #[serde(default)]
    pub remixes: i64,
    #[serde(default)]
    pub author: Maker,
    #[serde(default)]
    pub files: Vec<PublicationFile>,
    #[serde(default)]
    pub designs: Vec<Design>,
    #[serde(default)]
    pub attribution: Vec<AttributionEntry>,
    #[serde(default)]
    pub attribution_line: String,
    #[serde(default)]
    pub forked_from: Option<Lineage>,
    #[serde(default)]
    pub publications: Vec<PublicationSummary>,
    /// The parts of Pro and Enterprise libraries it uses, which keep their
    /// own licence (the service's `SubscriberPart`, mitcad#6093).
    #[serde(default)]
    pub subscriber_parts: Vec<SubscriberPart>,
}

/// A part of a Pro or Enterprise library in a publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubscriberPart {
    pub library: String,
    #[serde(default)]
    pub library_name: String,
    pub component: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub licence: String,
}

/// A file of a fork: the publication's design it references.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForkedFile {
    pub file_id: String,
    #[serde(default)]
    pub version_id: String,
    pub path: String,
    #[serde(default)]
    pub size: i64,
}

/// `POST /publications/{ref}/fork`: the new project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fork {
    pub project: Resource,
    #[serde(default)]
    pub files: Vec<ForkedFile>,
    #[serde(default)]
    pub attribution: Vec<AttributionEntry>,
    #[serde(default)]
    pub attribution_text: String,
    #[serde(default)]
    pub reused: bool,
}

/// What a search asks for; empty fields are left out of the call.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Search {
    /// The full text (title, tags, category and description).
    pub text: String,
    pub category: String,
    /// Tags every result carries (mitcad#2386), at most [`MAX_TAGS`]; the
    /// empty ones are left out, more are refused before anything is sent.
    pub tags: Vec<String>,
    /// The next page's cursor of the page before ("" the first page).
    pub cursor: String,
    /// `popular`, `new`, `forks` or `relevance` ("" the service's own).
    pub sort: String,
    /// Results per page, 1 to [`MAX_LIMIT`] (0: [`DEFAULT_LIMIT`]).
    pub limit: u32,
    /// Explore over projects only ([`Search::projects_path`]): drafts listed
    /// too (mitcad-cloud#54: Show drafts); else only published projects,
    /// the service's default. The publications' search has no drafts.
    pub include_drafts: bool,
}

impl Search {
    /// The publications' search with its query (`publications?q=…&limit=24`).
    pub fn path(&self) -> String {
        format!("publications?{}", self.query(false))
    }

    /// Explore over projects with its query (`projects?q=…&limit=24`,
    /// `include_drafts=true` with Show drafts).
    pub fn projects_path(&self) -> String {
        format!("projects?{}", self.query(self.include_drafts))
    }

    fn query(&self, drafts: bool) -> String {
        let mut query = Vec::new();
        let text: String = self.text.trim().chars().take(MAX_QUERY).collect();
        if !text.is_empty() {
            query.push(format!("q={}", encode(&text)));
        }
        if !self.category.is_empty() {
            query.push(format!("category={}", encode(&self.category)));
        }
        for tag in self.tags.iter().map(|tag| tag.trim()) {
            if !tag.is_empty() {
                query.push(format!("tag={}", encode(tag)));
            }
        }
        if !self.sort.is_empty() {
            query.push(format!("sort={}", encode(&self.sort)));
        }
        if drafts {
            query.push("include_drafts=true".to_owned());
        }
        let limit = if self.limit == 0 {
            DEFAULT_LIMIT
        } else {
            self.limit.min(MAX_LIMIT)
        };
        query.push(format!("limit={limit}"));
        if !self.cursor.is_empty() {
            query.push(format!("cursor={}", encode(&self.cursor)));
        }
        query.join("&")
    }
}

/// The `ord` of a thumbnail address that is the publication's own file
/// (`…/publications/<ref>/files/<ord>`); None for any other address.
pub fn thumbnail_ord(url: &str) -> Option<u32> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let mut parts = path.trim_end_matches('/').rsplit('/');
    let ord = parts.next()?.parse::<u32>().ok()?;
    let files = parts.next()?;
    let _publication = parts.next()?;
    let publications = parts.next()?;
    (files == "files" && publications == "publications").then_some(ord)
}

/// The project picture of a thumbnail address
/// (`…/projects/<id>/preview?v=<version>&size=thumb` or
/// `…/projects/<id>/pictures/<picture>?size=thumb`, mitcad#3997); None for
/// any other address, or one whose ids are not ids of MitCad Cloud.
pub fn project_picture(url: &str) -> Option<ProjectPicture> {
    let url = url.split('#').next().unwrap_or(url);
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let mut parts = path.trim_end_matches('/').rsplit('/');
    let last = parts.next()?;
    let (project, picture) = if last == "preview" {
        (parts.next()?, "")
    } else {
        let pictures = parts.next()?;
        if pictures != "pictures" {
            return None;
        }
        (parts.next()?, last)
    };
    if parts.next()? != "projects" || segment(project).is_err() {
        return None;
    }
    if !picture.is_empty() && segment(picture).is_err() {
        return None;
    }
    // The preview's version, as one id of letters, digits and dashes.
    let version = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("v="))
        .filter(|v| segment(v).is_ok())
        .filter(|_| picture.is_empty())
        .unwrap_or_default();
    Some(ProjectPicture {
        project: project.to_owned(),
        picture: picture.to_owned(),
        version: version.to_owned(),
    })
}

/// Whether the session of `service` is an account's (an OAuth sign-in),
/// not the app's own identity and not none.
pub fn has_account(service: &Service) -> bool {
    session::info(service).signed_in && !session::is_key_session(service)
}

/// A public call: with the account's access token when signed in with
/// one (once more after a refresh when the service refuses it), else
/// without a sign-in.
pub(crate) fn public<T>(
    service: &Service,
    path: &str,
    read: impl Fn(Response) -> Result<T>,
) -> Result<T> {
    public_request(service, Method::GET, path, None, read)
}

/// [`public`] by any method, with a JSON `body` when there is one
/// (mitcad#2983: opening a publication asks for its files with a POST).
pub(crate) fn public_request<T>(
    service: &Service,
    method: Method,
    path: &str,
    body: Option<&Value>,
    read: impl Fn(Response) -> Result<T>,
) -> Result<T> {
    let send = |token: Option<&str>| -> Result<T> {
        let mut request = client().request(method.clone(), service.url(path)?);
        if let Some(body) = body {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body.to_string());
        }
        if let Some(token) = token {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        read(request.send().map_err(|e| network(&e))?)
    };
    if has_account(service) {
        session::with_api(service, |api| send(Some(api.token())))
    } else {
        send(None)
    }
}

pub(crate) fn json_of<T: DeserializeOwned>(response: Response) -> Result<T> {
    answer(response)
}

fn bytes_of(response: Response) -> Result<Vec<u8>> {
    use std::io::Read;
    if !response.status().is_success() {
        return Err(failure(response));
    }
    let mut data = Vec::new();
    response
        .take(MAX_FILE + 1)
        .read_to_end(&mut data)
        .map_err(|e| {
            CloudError::new(ErrorClass::Network, format!("the download broke off: {e}"))
        })?;
    if data.len() as u64 > MAX_FILE {
        return Err(CloudError::new(
            ErrorClass::TooLarge,
            "the picture is larger than MitCad takes",
        ));
    }
    Ok(data)
}

/// A publication's id or short id as one path segment.
fn reference(text: &str) -> Result<&str> {
    segment(text).map_err(|_| CloudError::invalid("not a publication of MitCad Cloud"))
}

/// `GET /community`.
pub fn meta(service: &Service) -> Result<CommunityMeta> {
    public(service, "community", json_of)
}

/// `GET /publications`: one page; each card's thumbnail `ord` read from
/// its address.
pub fn search(service: &Service, search: &Search) -> Result<PublicationPage> {
    let mut page: PublicationPage = public(service, &search.path(), json_of)?;
    for card in &mut page.items {
        card.thumbnail_ord = card.thumbnail_url.as_deref().and_then(thumbnail_ord);
    }
    page.next_cursor = page.next_cursor.filter(|cursor| !cursor.is_empty());
    Ok(page)
}

/// `GET /projects` (Explore over projects, mitcad-cloud#54): one page,
/// drafts only with `include_drafts`; each card's thumbnail `ord` read
/// from its address when it is its publication's own file.
pub fn explore(service: &Service, search: &Search) -> Result<ProjectListing> {
    let mut page: ProjectListing = public(service, &search.projects_path(), json_of)?;
    for card in &mut page.items {
        card.thumbnail_ord = card.thumbnail_url.as_deref().and_then(thumbnail_ord);
        // A draft's thumbnail is its project's own picture (mitcad#3997).
        card.thumbnail_picture = match card.thumbnail_ord {
            Some(_) => None,
            None => card.thumbnail_url.as_deref().and_then(project_picture),
        };
    }
    page.next_cursor = page.next_cursor.filter(|cursor| !cursor.is_empty());
    Ok(page)
}

/// `GET /publications/{ref}`; its page's address made absolute.
pub fn publication(service: &Service, publication_ref: &str) -> Result<Publication> {
    let path = format!("publications/{}", reference(publication_ref)?);
    let mut publication: Publication = public(service, &path, json_of)?;
    if publication.url.starts_with('/') && !publication.url.starts_with("//") {
        publication.url = format!("{}{}", service.address, publication.url);
    }
    if !(publication.url.starts_with("https://") || publication.url.starts_with("http://")) {
        publication.url.clear();
    }
    Ok(publication)
}

/// `GET /publications/{ref}/files/{ord}`: the file's bytes.
pub fn file(service: &Service, publication_ref: &str, ord: u32) -> Result<Vec<u8>> {
    let path = format!("publications/{}/files/{ord}", reference(publication_ref)?);
    public(service, &path, bytes_of)
}

/// `GET /projects/{id}/preview?size=thumb` or
/// `GET /projects/{id}/pictures/{picture}?size=thumb` (mitcad#3997): a
/// project picture's 4:3 thumbnail, as public as the project's page.
pub fn project_picture_file(service: &Service, picture: &ProjectPicture) -> Result<Vec<u8>> {
    let project = segment(&picture.project)
        .map_err(|_| CloudError::invalid("not a project of MitCad Cloud"))?;
    let path = if picture.picture.is_empty() {
        let mut path = format!("projects/{project}/preview?size=thumb");
        if !picture.version.is_empty() {
            path.push_str(&format!("&v={}", encode(&picture.version)));
        }
        path
    } else {
        let id = segment(&picture.picture)
            .map_err(|_| CloudError::invalid("not a picture of MitCad Cloud"))?;
        format!("projects/{project}/pictures/{id}?size=thumb")
    };
    public(service, &path, bytes_of)
}

/// What a fork asks for (`ForkRequest`); empty fields are left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ForkRequest {
    /// The new project's name ("" the publication's project's).
    pub name: String,
    /// A space root or folder ("" the personal space).
    pub parent_id: String,
    /// A licence the original allows ("" the original's).
    pub licence: String,
    /// An earlier fork of the same designs in the same place answered
    /// instead of a new one (Insert from Community, mitcad#2360).
    pub reuse: bool,
}

impl ForkRequest {
    fn body(&self) -> Value {
        let mut body = json!({});
        if !self.name.trim().is_empty() {
            body["name"] = json!(self.name.trim().chars().take(255).collect::<String>());
        }
        if !self.parent_id.is_empty() {
            body["parent_id"] = json!(self.parent_id);
        }
        if !self.licence.is_empty() {
            body["licence"] = json!(self.licence);
        }
        if self.reuse {
            body["reuse"] = json!(true);
        }
        body
    }
}

/// `POST /publications/{ref}/fork`: a new project in the user's own space
/// that references the publication's designs. Needs an account: the app's
/// own identity or no sign-in is refused before anything is sent.
pub fn fork(service: &Service, publication_ref: &str, request: &ForkRequest) -> Result<Fork> {
    let path = format!("publications/{}/fork", reference(publication_ref)?);
    post_fork(service, &path, request)
}

/// `POST /projects/{id}/fork` (`forkProject`, mitcad-cloud#54): a project
/// without a publication (a draft) forked from its newest saved files, as
/// [`fork`] does a publication; the same account rule.
pub fn fork_project(service: &Service, project_id: &str, request: &ForkRequest) -> Result<Fork> {
    let id =
        segment(project_id).map_err(|_| CloudError::invalid("not a project of MitCad Cloud"))?;
    post_fork(service, &format!("projects/{id}/fork"), request)
}

fn post_fork(service: &Service, path: &str, request: &ForkRequest) -> Result<Fork> {
    if !has_account(service) {
        return Err(CloudError::new(
            ErrorClass::SignedOut,
            "copying a publication needs a MitCad Cloud account",
        ));
    }
    let body = request.body();
    session::with_api(service, |api| {
        let response = client()
            .post(service.url(path)?)
            .header(AUTHORIZATION, format!("Bearer {}", api.token()))
            .header(CONTENT_TYPE, "application/json")
            .body(body.to_string())
            .send()
            .map_err(|e| network(&e))?;
        answer(response)
    })
}

/// The JSON commands of the community (reference/documents.md "MitCad Cloud: the
/// community").
pub(crate) fn command(name: &str, command: &Value) -> Result<Value> {
    let text = |field: &str| -> Option<String> {
        command
            .get(field)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let needed = |field: &str| {
        text(field).ok_or_else(|| CloudError::invalid(format!("the command needs \"{field}\"")))
    };
    let service = Service::parse(&needed("service")?)?;
    match name {
        "community" => Ok(json!(meta(&service)?)),
        "publications" | "community_projects" => {
            let tags: Vec<String> = command
                .get("tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_owned)
                .collect();
            if tags.len() > MAX_TAGS {
                return Err(CloudError::invalid(format!(
                    "a search takes at most {MAX_TAGS} tags"
                )));
            }
            let request = Search {
                text: text("q").unwrap_or_default(),
                category: text("category").unwrap_or_default(),
                tags,
                cursor: text("cursor").unwrap_or_default(),
                sort: text("sort").unwrap_or_default(),
                limit: command
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(0, |limit| u32::try_from(limit).unwrap_or(MAX_LIMIT)),
                include_drafts: command
                    .get("include_drafts")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            };
            if name == "community_projects" {
                // Explore over projects, drafts with `include_drafts`
                // (mitcad-cloud#54, Insert from Community: mitcad#2360).
                return Ok(json!(explore(&service, &request)?));
            }
            Ok(json!(search(&service, &request)?))
        }
        "publication" => {
            let publication = publication(&service, &needed("ref")?)?;
            Ok(json!({"publication": publication, "account": has_account(&service)}))
        }
        "publication_file" => {
            let ord = command
                .get("ord")
                .and_then(Value::as_u64)
                .and_then(|ord| u32::try_from(ord).ok())
                .ok_or_else(|| CloudError::invalid("the command needs \"ord\""))?;
            let path = needed("path")?;
            let data = file(&service, &needed("ref")?, ord)?;
            mitcad_model::file::write_atomically(Path::new(&path), &data)
                .map_err(|e| CloudError::io("the picture could not be kept", &e))?;
            Ok(json!({"path": path, "size": data.len()}))
        }
        "project_picture" => {
            // A draft's thumbnail (mitcad#3997): its project's preview
            // picture or a picture of its page.
            let picture = ProjectPicture {
                project: needed("project")?,
                picture: text("picture").unwrap_or_default(),
                version: text("version").unwrap_or_default(),
            };
            let path = needed("path")?;
            let data = project_picture_file(&service, &picture)?;
            mitcad_model::file::write_atomically(Path::new(&path), &data)
                .map_err(|e| CloudError::io("the picture could not be kept", &e))?;
            Ok(json!({"path": path, "size": data.len()}))
        }
        "publication_fork" => {
            let request = ForkRequest {
                name: text("name").unwrap_or_default(),
                parent_id: text("parent_id").unwrap_or_default(),
                licence: text("licence").unwrap_or_default(),
                reuse: command
                    .get("reuse")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            };
            let fork = fork(&service, &needed("ref")?, &request)?;
            // The space's name, for the working copy's folder.
            let space_id = fork.project.space_id.clone().unwrap_or_default();
            let space_name = session::with_api(&service, |api| api.spaces())
                .ok()
                .and_then(|spaces| spaces.into_iter().find(|space| space.id == space_id))
                .map(|space| space.name)
                .unwrap_or_default();
            Ok(json!({"fork": fork, "space_name": space_name}))
        }
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_names_only_what_it_asks() {
        assert_eq!(Search::default().path(), "publications?limit=24");
        let search = Search {
            text: "  spur gear ".to_owned(),
            category: "Tools & jigs".to_owned(),
            tags: Vec::new(),
            cursor: "24".to_owned(),
            sort: String::new(),
            limit: 100,
            include_drafts: false,
        };
        assert_eq!(
            search.path(),
            "publications?q=spur%20gear&category=Tools%20%26%20jigs&limit=48&cursor=24"
        );
        // Each tag repeated as the service takes them (mitcad#2386); an
        // empty one left out.
        let tagged = Search {
            tags: vec!["workshop".to_owned(), " ".to_owned(), "hex-key".to_owned()],
            ..Search::default()
        };
        assert_eq!(
            tagged.path(),
            "publications?tag=workshop&tag=hex-key&limit=24"
        );
        // Show drafts (mitcad-cloud#54): Explore over projects only, when
        // asked; published only is the service's default, and the
        // publications' search has no drafts.
        let drafts = Search {
            include_drafts: true,
            ..Search::default()
        };
        assert_eq!(
            drafts.projects_path(),
            "projects?include_drafts=true&limit=24"
        );
        assert_eq!(drafts.path(), "publications?limit=24");
        assert_eq!(Search::default().projects_path(), "projects?limit=24");
        // The service takes 200 characters of text at most.
        let long = Search {
            text: "x".repeat(300),
            ..Search::default()
        };
        assert!(long.path().contains(&format!("q={}&", "x".repeat(200))));
    }

    #[test]
    fn a_thumbnail_ord_only_from_the_publications_own_file() {
        assert_eq!(
            thumbnail_ord("https://cloud.example/api/v1/publications/ab12/files/0"),
            Some(0)
        );
        assert_eq!(
            thumbnail_ord("/api/v1/publications/ab12/files/3?size=small"),
            Some(3)
        );
        assert_eq!(thumbnail_ord("https://cdn.example/thumbs/ab12.png"), None);
        assert_eq!(thumbnail_ord("https://cloud.example/files/3"), None);
        assert_eq!(thumbnail_ord(""), None);
    }

    #[test]
    fn a_drafts_thumbnail_is_its_projects_picture() {
        // The preview picture by its version (mitcad#3997).
        assert_eq!(
            project_picture("/api/v1/projects/1f2e-77/preview?v=0a1b2c3d&size=thumb"),
            Some(ProjectPicture {
                project: "1f2e-77".to_owned(),
                picture: String::new(),
                version: "0a1b2c3d".to_owned(),
            })
        );
        // A picture of the page, by its id.
        assert_eq!(
            project_picture("https://cloud.example/api/v1/projects/p-9/pictures/c-4?size=thumb"),
            Some(ProjectPicture {
                project: "p-9".to_owned(),
                picture: "c-4".to_owned(),
                version: String::new(),
            })
        );
        // A publication's file, another address or a path is none.
        assert_eq!(project_picture("/api/v1/publications/ab12/files/0"), None);
        assert_eq!(project_picture("https://cdn.example/preview"), None);
        assert_eq!(project_picture("/api/v1/projects/../preview?v=1"), None);
        assert_eq!(project_picture(""), None);
    }

    #[test]
    fn a_fork_request_leaves_out_what_is_not_chosen() {
        assert_eq!(ForkRequest::default().body(), json!({}));
        let request = ForkRequest {
            name: " Gears ".to_owned(),
            parent_id: String::new(),
            licence: "CC-BY-SA-4.0".to_owned(),
            reuse: false,
        };
        assert_eq!(
            request.body(),
            json!({"name": "Gears", "licence": "CC-BY-SA-4.0"})
        );
        // Insert from Community reuses an earlier fork (mitcad#2360).
        let reuse = ForkRequest {
            reuse: true,
            ..ForkRequest::default()
        };
        assert_eq!(reuse.body(), json!({"reuse": true}));
    }
}
