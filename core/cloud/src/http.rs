// SPDX-License-Identifier: MIT
//! The REST client: one call per endpoint the application uses, JSON in
//! and out, the service's errors read into [`CloudError`]s.
//!
//! The service's address is checked here: `https`, or `http` only to this
//! computer (a test service on the loopback address), never with
//! credentials in it.

use std::time::Duration;

use reqwest::Method;
use reqwest::blocking::{Client, Response};
use reqwest::header::{
    AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue, USER_AGENT,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::feedback::{FeedbackReport, IssuePage, Policy, ReportKinds, ReportPage, UploadState};
use crate::types::{
    AccessReport, Account, AccountUsage, EventTicket, Grant, LockState, MissingBlob, MissingBlobs,
    Resource, ResourcePage, Space, Usage, Version, VersionPage,
};

/// The client's id at the service (a first-party client with a loopback
/// redirect).
pub const CLIENT_ID: &str = "mitcad-app";
/// The longest JSON answer read (a page of a listing, an access report).
const MAX_JSON: u64 = 16 << 20;
/// The longest blob downloaded (a design file or a B-rep file).
pub const MAX_BLOB: u64 = 2 << 30;

/// A service's address, checked: its API's base (`…/api/v1/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// As the user gave it, without a trailing slash (the key of its
    /// sign-in and of its working copies).
    pub address: String,
    base: reqwest::Url,
}

impl Service {
    pub fn parse(address: &str) -> Result<Self> {
        let address = address.trim().trim_end_matches('/');
        let bad = |why: &str| {
            CloudError::new(
                ErrorClass::Invalid,
                format!("the MitCad Cloud address is not usable: {why}"),
            )
        };
        let url = reqwest::Url::parse(address).map_err(|_| bad("it is not a web address"))?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(bad("it holds a user name or password"));
        }
        if url.query().is_some() || url.fragment().is_some() {
            return Err(bad("it has a query or a fragment"));
        }
        match url.scheme() {
            "https" => {}
            "http" if is_loopback(&url) => {}
            "http" => return Err(bad("only https is allowed, except to this computer")),
            _ => return Err(bad("it is not an https address")),
        }
        let base = reqwest::Url::parse(&format!("{address}/api/v1/"))
            .map_err(|_| bad("it is not a web address"))?;
        Ok(Self {
            address: address.to_owned(),
            base,
        })
    }

    /// The URL of an API path (`spaces`, `files/…/versions`).
    pub fn url(&self, path: &str) -> Result<reqwest::Url> {
        self.base
            .join(path.trim_start_matches('/'))
            .map_err(|_| CloudError::invalid(format!("not an API path: {path}")))
    }

    /// The WebSocket URL of the event stream.
    pub fn events_url(&self) -> Result<reqwest::Url> {
        let mut url = self.url("events")?;
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme)
            .map_err(|()| CloudError::invalid("no WebSocket address"))?;
        Ok(url)
    }
}

pub(crate) fn is_loopback(url: &reqwest::Url) -> bool {
    let Some(name) = url.host_str() else {
        return false;
    };
    let bare = name.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return ip.is_loopback();
    }
    name.eq_ignore_ascii_case("localhost")
}

/// The header that tells the service the app's version and platform
/// (mitcad#2354; the service's `docs/app-identity.md` §9):
/// `X-MitCad-App: 0.72.0 (linux-x86_64)`. Nothing else about the computer
/// or the user is sent.
pub const APP_HEADER: &str = "x-mitcad-app";
/// The longest version and platform the contract takes.
const APP_FIELD_MAX: usize = 32;

/// The app's release version, set once at start-up ([`set_app_version`]);
/// the crate's own (the workspace's, without a test build's suffix) when
/// the app never set it or set it after the first request.
static APP_VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Sets the app's release version as About shows it (`0.72.0`,
/// `0.72.0-rc.1`) for every request to the service, once, before the first
/// request; false when it was already fixed (set before, or a request was
/// made). Characters the contract does not take are left out; a version
/// that does not start with a digit leaves the crate's own.
pub fn set_app_version(version: &str) -> bool {
    let version = sanitized_version(version).unwrap_or_else(crate_version);
    APP_VERSION.set(version).is_ok()
}

fn crate_version() -> String {
    mitcad_appinfo::version().to_owned()
}

fn app_version() -> &'static str {
    APP_VERSION.get_or_init(crate_version)
}

/// The version as the contract takes it: `[0-9A-Za-z.+-]`, at most 32
/// characters, starting with a digit; `None` when nothing usable is left.
pub(crate) fn sanitized_version(version: &str) -> Option<String> {
    let kept: String = version
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
        .take(APP_FIELD_MAX)
        .collect();
    kept.starts_with(|c: char| c.is_ascii_digit())
        .then_some(kept)
}

/// The platform as the contract takes it: `<os>-<arch>` in lower case
/// (`linux-x86_64`, `windows-x86_64`, `macos-aarch64`), at most 32
/// characters of `[0-9a-z._-]`.
pub(crate) fn sanitized_platform(os: &str, arch: &str) -> String {
    let kept: String = format!("{os}-{arch}")
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
        .take(APP_FIELD_MAX)
        .collect();
    if kept.is_empty() {
        "unknown".to_owned()
    } else {
        kept
    }
}

fn platform() -> String {
    sanitized_platform(std::env::consts::OS, std::env::consts::ARCH)
}

/// The value of [`APP_HEADER`]: `<version> (<platform>)`.
pub(crate) fn app_header_value() -> String {
    format!("{} ({})", app_version(), platform())
}

/// The User-Agent: `MitCad/<version> (<platform>)`.
pub(crate) fn user_agent() -> String {
    format!("MitCad/{} ({})", app_version(), platform())
}

/// The headers every request carries: the User-Agent and [`APP_HEADER`].
/// Their values are sanitised, so they are always valid header values.
pub(crate) fn default_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(&user_agent()) {
        headers.insert(USER_AGENT, value);
    }
    if let Ok(value) = HeaderValue::from_str(&app_header_value()) {
        headers.insert(HeaderName::from_static(APP_HEADER), value);
    }
    headers
}

/// The blocking HTTP client, made once (its connection pool is shared);
/// its default headers name the app ([`default_headers`]) on every call:
/// registration, key sign-in, the OAuth exchange and refresh, the API and
/// uploads.
pub(crate) fn client() -> &'static Client {
    static CLIENT: std::sync::OnceLock<Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        // reqwest builds its TLS configuration from the process's default
        // provider; ring, as core/vcs installs it. A later call finds it.
        let _ = rustls::crypto::ring::default_provider().install_default();
        Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(300))
            .default_headers(default_headers())
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

/// A transport failure: the service could not be reached.
pub(crate) fn network(error: &reqwest::Error) -> CloudError {
    CloudError::new(ErrorClass::Network, "MitCad Cloud is not reachable")
        .with_detail(json!({"code": "network", "error": error.to_string()}))
}

/// The service's error answer read into a [`CloudError`].
pub(crate) fn failure(response: Response) -> CloudError {
    let status = response.status().as_u16();
    let body: Value = read_json_limited(response).unwrap_or(Value::Null);
    let code = body
        .get("code")
        .or_else(|| body.get("error"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let class = match (status, code.as_str()) {
        (_, "unknown_licence") => ErrorClass::BadRequest,
        (_, "not_newest") => ErrorClass::NotNewest,
        (_, "lock_required") => ErrorClass::LockRequired,
        (_, "locked") => ErrorClass::Locked,
        (_, "too_large" | "too_many_attachments") => ErrorClass::TooLarge,
        (_, "policy_private") => ErrorClass::Forbidden,
        (_, "pro_required") => ErrorClass::ProRequired,
        (_, "always_public") => ErrorClass::AlwaysPublic,
        (_, "subscription_required") => ErrorClass::SubscriptionRequired,
        (_, "design_private" | "licence_required") => ErrorClass::BadRequest,
        // Settings sync (mitcad#1959): another computer saved the profile
        // first; the profile's settings are over its limit.
        (_, "version_conflict") => ErrorClass::NotNewest,
        (_, "document_too_large") => ErrorClass::TooLarge,
        (_, "quota_exceeded") | (413, _) => ErrorClass::QuotaExceeded,
        (_, "name_taken") => ErrorClass::NameTaken,
        (_, "invalid_grant") | (401, _) => ErrorClass::SignInEnded,
        (403, _) => ErrorClass::Forbidden,
        (404, _) => ErrorClass::NotFound,
        (423, _) => ErrorClass::Locked,
        (429, _) => ErrorClass::TooManyRequests,
        (400, _) => ErrorClass::BadRequest,
        (500..=599, _) => ErrorClass::Network,
        _ => ErrorClass::Other,
    };
    let message = match class {
        ErrorClass::NotNewest => "someone else saved a newer version first",
        ErrorClass::LockRequired => "saving needs the edit lock",
        ErrorClass::Locked => "someone else is editing it",
        ErrorClass::QuotaExceeded => "the storage is full",
        ErrorClass::NameTaken => "the name is taken",
        ErrorClass::SignInEnded => "the MitCad Cloud sign-in has ended",
        ErrorClass::Forbidden if code == "policy_private" => {
            "your organization keeps reports private"
        }
        ErrorClass::Forbidden => "you do not have the right for this",
        ErrorClass::TooLarge if code == "document_too_large" => {
            "the settings are larger than one profile holds"
        }
        ErrorClass::TooLarge => "the report is larger than MitCad Cloud takes",
        ErrorClass::ProRequired => "private projects need MitCad Cloud Pro",
        ErrorClass::AlwaysPublic => "every project is public, from its first save",
        ErrorClass::SubscriptionRequired => match body["details"]["level"].as_str() {
            Some("enterprise") => "getting this library needs a MitCad Enterprise subscription",
            Some("pro") => "getting this library needs a MitCad Pro or Enterprise subscription",
            _ => "getting this library needs a MitCad subscription",
        },
        ErrorClass::NotFound => "it does not exist, or you cannot see it",
        ErrorClass::TooManyRequests => "too many attempts; try again later",
        ErrorClass::BadRequest if code == "design_private" => "a design is always sent privately",
        ErrorClass::BadRequest if code == "unknown_licence" => {
            "MitCad Cloud does not take that license"
        }
        ErrorClass::BadRequest if code == "licence_required" => "a public project needs a license",
        ErrorClass::BadRequest => "MitCad Cloud refused the request",
        ErrorClass::Network => "MitCad Cloud is not available just now",
        _ => "MitCad Cloud answered with an error",
    };
    // The reporting limits' and the vote limit's refusals (mitcad-cloud#84,
    // #85): the service's own sentence names the kind and never a number,
    // and it is the whole reason, so it is the message.
    let message = match refusal_words(&code, &body) {
        Some(words) => words,
        None => message.to_owned(),
    };
    let mut detail = json!({"status": status, "code": code});
    if let Some(text) = body.get("message").and_then(Value::as_str) {
        detail["message"] = json!(text);
    }
    if let Some(details) = body.get("details") {
        detail["details"] = details.clone();
    }
    CloudError::new(class, message).with_detail(detail)
}

/// The longest refusal of the service shown as it wrote it.
const REFUSAL_MAX: usize = 300;

/// The words of a refusal the service explains itself: a report kind the
/// reporting limits close (`report_kind_closed`: "Could not send the
/// report: a feature request needs more karma from your earlier reports
/// than you have now.") and a vote below the minimum karma (`vote_karma`).
/// The service's `message` when it is a short plain sentence, else words
/// of the client's own; None for any other code.
pub(crate) fn refusal_words(code: &str, body: &Value) -> Option<String> {
    let own = match code {
        "report_kind_closed" => {
            "Could not send the report: this kind of report needs more karma from your earlier reports than you have now."
        }
        "vote_karma" => {
            "Could not vote: voting needs more karma from your earlier reports than you have now."
        }
        _ => return None,
    };
    let said = body
        .get("message")
        .and_then(Value::as_str)
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty() && text.chars().count() <= REFUSAL_MAX);
    Some(said.unwrap_or_else(|| own.to_owned()))
}

fn read_json_limited(response: Response) -> Option<Value> {
    use std::io::Read;
    let mut text = Vec::new();
    response.take(MAX_JSON).read_to_end(&mut text).ok()?;
    serde_json::from_slice(&text).ok()
}

/// The answer's JSON, or the failure it reports.
pub(crate) fn answer<T: DeserializeOwned>(response: Response) -> Result<T> {
    if !response.status().is_success() {
        return Err(failure(response));
    }
    use std::io::Read;
    let mut text = Vec::new();
    response
        .take(MAX_JSON)
        .read_to_end(&mut text)
        .map_err(|e| CloudError::new(ErrorClass::Network, format!("the answer broke off: {e}")))?;
    serde_json::from_slice(&text).map_err(|e| {
        CloudError::new(
            ErrorClass::Other,
            "MitCad Cloud answered with something MitCad cannot read",
        )
        .with_detail(json!({"code": "bad_answer", "error": e.to_string()}))
    })
}

/// The API with a signed-in user's access token.
#[derive(Debug, Clone)]
pub struct Api {
    pub service: Service,
    token: String,
}

impl Api {
    pub fn new(service: Service, token: impl Into<String>) -> Self {
        Self {
            service,
            token: token.into(),
        }
    }

    fn send(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Response> {
        let mut request = client()
            .request(method, self.service.url(path)?)
            .header(AUTHORIZATION, format!("Bearer {}", self.token));
        if let Some(body) = body {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body.to_string());
        }
        request.send().map_err(|e| network(&e))
    }

    fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T> {
        answer(self.send(method, path, body.as_ref())?)
    }

    fn call_empty(&self, method: Method, path: &str) -> Result<()> {
        let response = self.send(method, path, None)?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(failure(response))
        }
    }

    pub fn account(&self) -> Result<Account> {
        self.call(Method::GET, "account", None)
    }

    pub fn spaces(&self) -> Result<Vec<Space>> {
        self.call(Method::GET, "spaces", None)
    }

    pub fn shared(&self) -> Result<Vec<Resource>> {
        self.call(Method::GET, "shared", None)
    }

    pub fn resource(&self, id: &str) -> Result<Resource> {
        self.call(Method::GET, &format!("resources/{}", segment(id)?), None)
    }

    /// Every child of a space root, folder or project (all pages).
    pub fn children(&self, id: &str) -> Result<Vec<Resource>> {
        let mut items = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut path = format!("resources/{}/children?limit=500", segment(id)?);
            if let Some(cursor) = &cursor {
                path.push_str("&cursor=");
                path.push_str(&encode(cursor));
            }
            let page: ResourcePage = self.call(Method::GET, &path, None)?;
            items.extend(page.items);
            match page.next_cursor {
                Some(next) if !next.is_empty() && items.len() < 100_000 => cursor = Some(next),
                _ => return Ok(items),
            }
        }
    }

    pub fn create_resource(&self, parent: &str, kind: &str, name: &str) -> Result<Resource> {
        self.call(
            Method::POST,
            "resources",
            Some(json!({"parent_id": parent, "kind": kind, "name": name})),
        )
    }

    /// A new project with its licence (an SPDX id; None for none).
    pub fn create_project(
        &self,
        parent: &str,
        name: &str,
        licence: Option<&str>,
    ) -> Result<Resource> {
        self.call(
            Method::POST,
            "resources",
            Some(json!({"parent_id": parent, "kind": "project", "name": name, "licence": licence})),
        )
    }

    pub fn versions(&self, file: &str, limit: usize) -> Result<Vec<Version>> {
        let page: VersionPage = self.call(
            Method::GET,
            &format!("files/{}/versions?limit={limit}", segment(file)?),
            None,
        )?;
        Ok(page.items)
    }

    /// A page of a design's versions, newest first, from `cursor` (the
    /// page before's `next_cursor`; None the first); for a link's version
    /// (mitcad#2403).
    pub fn versions_page(
        &self,
        file: &str,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<VersionPage> {
        let mut path = format!("files/{}/versions?limit={limit}", segment(file)?);
        if let Some(cursor) = cursor {
            path.push_str(&format!("&cursor={}", encode(cursor)));
        }
        self.call(Method::GET, &path, None)
    }

    pub fn version(&self, file: &str, version: &str) -> Result<Version> {
        self.call(
            Method::GET,
            &format!("files/{}/versions/{}", segment(file)?, segment(version)?),
            None,
        )
    }

    pub fn create_version(
        &self,
        file: &str,
        base: Option<&str>,
        content: &str,
        refs: &[String],
        message: &str,
    ) -> Result<Version> {
        self.call(
            Method::POST,
            &format!("files/{}/versions", segment(file)?),
            Some(json!({"base_version_id": base, "content_sha256": content,
                        "blob_refs": refs, "message": message})),
        )
    }

    /// A blob a version references, whole.
    pub fn blob(&self, file: &str, version: &str, sha256: &str) -> Result<Vec<u8>> {
        use std::io::Read;
        let response = self.send(
            Method::GET,
            &format!(
                "files/{}/versions/{}/blobs/{}",
                segment(file)?,
                segment(version)?,
                segment(sha256)?
            ),
            None,
        )?;
        if !response.status().is_success() {
            return Err(failure(response));
        }
        let mut data = Vec::new();
        response
            .take(MAX_BLOB)
            .read_to_end(&mut data)
            .map_err(|e| {
                CloudError::new(ErrorClass::Network, format!("the download broke off: {e}"))
            })?;
        Ok(data)
    }

    pub fn missing_blobs(&self, space: &str, blobs: &[(String, u64)]) -> Result<MissingBlobs> {
        let list: Vec<Value> = blobs
            .iter()
            .map(|(sha256, size)| json!({"sha256": sha256, "size": size}))
            .collect();
        self.call(
            Method::POST,
            &format!("spaces/{}/blobs/missing", segment(space)?),
            Some(json!({"blobs": list})),
        )
    }

    /// Uploads a blob: through the API, or to its presigned address and
    /// then recorded.
    pub fn upload_blob(&self, space: &str, blob: &MissingBlob, data: Vec<u8>) -> Result<()> {
        match &blob.upload_url {
            Some(url) if !url.is_empty() => {
                let mut headers = HeaderMap::new();
                for (name, value) in blob.upload_headers.iter().flatten() {
                    if let (Ok(name), Some(Ok(value))) = (
                        HeaderName::from_bytes(name.as_bytes()),
                        value.as_str().map(HeaderValue::from_str),
                    ) {
                        headers.insert(name, value);
                    }
                }
                let response = client()
                    .put(url)
                    .headers(headers)
                    .body(data)
                    .send()
                    .map_err(|e| network(&e))?;
                if !response.status().is_success() {
                    return Err(failure(response));
                }
                self.call_empty(
                    Method::POST,
                    &format!(
                        "spaces/{}/blobs/{}/commit",
                        segment(space)?,
                        segment(&blob.sha256)?
                    ),
                )
            }
            _ => {
                let response = client()
                    .put(self.service.url(&format!(
                        "spaces/{}/blobs/{}",
                        segment(space)?,
                        segment(&blob.sha256)?
                    ))?)
                    .header(AUTHORIZATION, format!("Bearer {}", self.token))
                    .header(CONTENT_TYPE, "application/octet-stream")
                    .body(data)
                    .send()
                    .map_err(|e| network(&e))?;
                if response.status().is_success() {
                    Ok(())
                } else {
                    Err(failure(response))
                }
            }
        }
    }

    pub fn lock(&self, file: &str) -> Result<LockState> {
        self.call(Method::GET, &format!("files/{}/lock", segment(file)?), None)
    }

    pub fn acquire_lock(&self, file: &str, client_name: &str, idle: bool) -> Result<LockState> {
        self.call(
            Method::POST,
            &format!("files/{}/lock", segment(file)?),
            Some(json!({"client": client_name, "state": if idle { "idle" } else { "active" }})),
        )
    }

    pub fn release_lock(
        &self,
        file: &str,
        hand_to: Option<&str>,
        force: bool,
    ) -> Result<LockState> {
        let mut path = format!("files/{}/lock", segment(file)?);
        let mut query = Vec::new();
        if let Some(account) = hand_to {
            query.push(format!("hand_to={}", encode(account)));
        }
        if force {
            query.push("force=true".to_owned());
        }
        if !query.is_empty() {
            path.push('?');
            path.push_str(&query.join("&"));
        }
        self.call(Method::DELETE, &path, None)
    }

    pub fn request_lock(&self, file: &str, message: &str) -> Result<LockState> {
        self.call(
            Method::POST,
            &format!("files/{}/lock/requests", segment(file)?),
            Some(json!({"message": message})),
        )
    }

    pub fn answer_lock_request(
        &self,
        file: &str,
        request: &str,
        answer: &str,
        message: &str,
    ) -> Result<LockState> {
        self.call(
            Method::PATCH,
            &format!(
                "files/{}/lock/requests/{}",
                segment(file)?,
                segment(request)?
            ),
            Some(json!({"answer": answer, "message": message})),
        )
    }

    pub fn withdraw_lock_request(&self, file: &str, request: &str) -> Result<()> {
        self.call_empty(
            Method::DELETE,
            &format!(
                "files/{}/lock/requests/{}",
                segment(file)?,
                segment(request)?
            ),
        )
    }

    pub fn access(&self, resource: &str) -> Result<AccessReport> {
        self.call(
            Method::GET,
            &format!("resources/{}/access", segment(resource)?),
            None,
        )
    }

    pub fn grants(&self, resource: &str) -> Result<Vec<Grant>> {
        self.call(
            Method::GET,
            &format!("resources/{}/grants", segment(resource)?),
            None,
        )
    }

    pub fn create_grant(&self, resource: &str, body: Value) -> Result<Grant> {
        self.call(
            Method::POST,
            &format!("resources/{}/grants", segment(resource)?),
            Some(body),
        )
    }

    pub fn delete_grant(&self, grant: &str) -> Result<()> {
        self.call_empty(Method::DELETE, &format!("grants/{}", segment(grant)?))
    }

    pub fn space_usage(&self, space: &str) -> Result<Usage> {
        self.call(
            Method::GET,
            &format!("spaces/{}/usage", segment(space)?),
            None,
        )
    }

    // Reorganizing in the cloud (mitcad#2336, the Start page's groups).

    /// The caller's plan and its personal space's storage.
    pub fn account_usage(&self) -> Result<AccountUsage> {
        self.call(Method::GET, "usage", None)
    }

    /// Renames, moves or makes private or public (`ResourceUpdate`: only
    /// the fields sent change).
    pub fn update_resource(&self, id: &str, body: Value) -> Result<Resource> {
        self.call(
            Method::PATCH,
            &format!("resources/{}", segment(id)?),
            Some(body),
        )
    }

    /// The tags in use that start with `q`, the most used first
    /// (`GET /tags`, mitcad-cloud#52): `[{tag, uses}]`.
    pub fn suggest_tags(&self, q: &str) -> Result<Value> {
        self.call(Method::GET, &format!("tags?q={}&limit=20", encode(q)), None)
    }

    /// Publishes a project (`POST /projects/{id}/publications`,
    /// `PublicationCreate`, mitcad#2363): the service's `Publication`.
    pub fn create_publication(&self, project: &str, body: &Value) -> Result<Value> {
        self.call(
            Method::POST,
            &format!("projects/{}/publications", segment(project)?),
            Some(body.clone()),
        )
    }

    /// Deletes a folder, project or file with everything in it: it goes to
    /// the service's trash, from where [`Api::restore_resource`] takes it
    /// back until it is purged.
    pub fn delete_resource(&self, id: &str) -> Result<()> {
        self.call_empty(Method::DELETE, &format!("resources/{}", segment(id)?))
    }

    /// Takes a deleted folder, project or file back from the trash with
    /// what was deleted with it (`POST /resources/{id}/restore`, mitcad#2386).
    pub fn restore_resource(&self, id: &str) -> Result<Resource> {
        self.call(
            Method::POST,
            &format!("resources/{}/restore", segment(id)?),
            None,
        )
    }

    /// A new project with its licence, kept private when `private` (Pro or
    /// an organisation's space).
    pub fn create_project_private(
        &self,
        parent: &str,
        name: &str,
        licence: Option<&str>,
        private: bool,
    ) -> Result<Resource> {
        let mut body =
            json!({"parent_id": parent, "kind": "project", "name": name, "licence": licence});
        if private {
            body["private"] = json!(true);
        }
        self.call(Method::POST, "resources", Some(body))
    }

    pub fn event_ticket(&self) -> Result<EventTicket> {
        self.call(Method::POST, "events/ticket", None)
    }

    /// The access token, for the event stream's upgrade request.
    pub(crate) fn token(&self) -> &str {
        &self.token
    }
}

// The Community library (mitcad#2776, the `libraries` module): answers
// kept as JSON, as the app reads them.
impl Api {
    pub fn get_json(&self, path: &str) -> Result<Value> {
        self.call(Method::GET, path, None)
    }

    pub fn post_json(&self, path: &str, body: &Value) -> Result<Value> {
        self.call(Method::POST, path, Some(body.clone()))
    }

    pub fn put_json(&self, path: &str, body: &Value) -> Result<Value> {
        self.call(Method::PUT, path, Some(body.clone()))
    }
}

// Settings sync (mitcad#1959, the `settings` module).
impl Api {
    pub fn patch_json(&self, path: &str, body: &Value) -> Result<Value> {
        self.call(Method::PATCH, path, Some(body.clone()))
    }

    pub fn delete_path(&self, path: &str) -> Result<()> {
        self.call_empty(Method::DELETE, path)
    }

    /// A file's bytes, at most `most` of them.
    pub fn get_bytes(&self, path: &str, most: u64) -> Result<Vec<u8>> {
        use std::io::Read;
        let response = self.send(Method::GET, path, None)?;
        if !response.status().is_success() {
            return Err(failure(response));
        }
        let mut data = Vec::new();
        response
            .take(most + 1)
            .read_to_end(&mut data)
            .map_err(|e| {
                CloudError::new(ErrorClass::Network, format!("the download broke off: {e}"))
            })?;
        if data.len() as u64 > most {
            return Err(CloudError::invalid("the file is larger than MitCad takes"));
        }
        Ok(data)
    }
}

/// The Community feedback policy, without an account or app identity.
pub(crate) fn feedback_policy_without_account(service: &Service) -> Result<Policy> {
    let response = client()
        .get(service.url("feedback/policy")?)
        .send()
        .map_err(|error| network(&error))?;
    answer(response)
}

// Feedback and bug reports (mitcad#1961, the `feedback` module).
impl Api {
    pub fn feedback_policy(&self) -> Result<Policy> {
        self.call(Method::GET, "feedback/policy", None)
    }

    /// The caller's report kinds and whether each is open now
    /// (mitcad-cloud#84); every kind open from a service without them.
    pub fn feedback_report_kinds(&self) -> Result<ReportKinds> {
        match self.call(Method::GET, "feedback/report-kinds", None) {
            Err(error) if error.class == ErrorClass::NotFound => Ok(ReportKinds::default()),
            other => other,
        }
    }

    /// Records a report and its attachments (not seen by anyone until it is
    /// submitted); the answer names each attachment's upload.
    pub fn create_report(&self, body: &Value) -> Result<FeedbackReport> {
        self.call(Method::POST, "feedback/reports", Some(body.clone()))
    }

    pub fn submit_report(&self, report: &str) -> Result<FeedbackReport> {
        self.call(
            Method::POST,
            &format!("feedback/reports/{}/submit", segment(report)?),
            None,
        )
    }

    /// How much of a resumable upload has arrived.
    pub fn upload_state(&self, upload: &str) -> Result<UploadState> {
        self.call(Method::GET, &format!("uploads/{}", segment(upload)?), None)
    }

    /// The next chunk of a resumable upload at `offset` (the bytes the
    /// service has).
    pub fn append_upload(&self, upload: &str, offset: u64, data: &[u8]) -> Result<UploadState> {
        let response = client()
            .patch(self.service.url(&format!("uploads/{}", segment(upload)?))?)
            .header(AUTHORIZATION, format!("Bearer {}", self.token))
            .header(CONTENT_TYPE, "application/octet-stream")
            .header("Upload-Offset", offset.to_string())
            .body(data.to_vec())
            .send()
            .map_err(|e| network(&e))?;
        answer(response)
    }

    /// Joins the chunks: the service checks the size and the hash.
    pub fn complete_upload(&self, upload: &str) -> Result<()> {
        self.call_empty(
            Method::POST,
            &format!("uploads/{}/complete", segment(upload)?),
        )
    }

    /// The user's own reports, newest first (all pages, at most 1000).
    pub fn feedback_reports(&self) -> Result<Vec<FeedbackReport>> {
        let mut items = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut path = "feedback/reports?mine=true&limit=100".to_owned();
            if let Some(cursor) = &cursor {
                path.push_str("&cursor=");
                path.push_str(&encode(cursor));
            }
            let page: ReportPage = self.call(Method::GET, &path, None)?;
            items.extend(page.items);
            match page.next_cursor {
                Some(next) if !next.is_empty() && items.len() < 1000 => cursor = Some(next),
                _ => return Ok(items),
            }
        }
    }

    /// One of the user's reports with its replies.
    pub fn feedback_report(&self, report: &str) -> Result<FeedbackReport> {
        self.call(
            Method::GET,
            &format!("feedback/reports/{}", segment(report)?),
            None,
        )
    }

    /// Issues like a title: public ones and the user's organisation's
    /// private ones.
    pub fn similar_issues(&self, query: &str) -> Result<Vec<crate::feedback::IssueSummary>> {
        Ok(self.similar_issues_page(query)?.items)
    }

    /// The board's page of issues like a title, with its counts by kind.
    pub fn similar_issues_page(&self, query: &str) -> Result<IssuePage> {
        let query: String = query.chars().take(200).collect();
        self.call(
            Method::GET,
            &format!("feedback/issues?q={}&limit=5", encode(&query)),
            None,
        )
    }

    /// The board's vote on an issue (thumbs up); refused below the minimum
    /// karma to vote (`vote_karma`, mitcad-cloud#85) in the service's
    /// words. The app's Me Too votes through [`Api::me_too`].
    pub fn vote_issue(&self, issue: &str) -> Result<Value> {
        self.call(
            Method::PUT,
            &format!("feedback/issues/{}/vote", segment(issue)?),
            None,
        )
    }

    /// The issue a duplicate key belongs to, None when there is none the
    /// user may see.
    pub fn known_issue(&self, key: &str) -> Result<Option<crate::feedback::KnownIssue>> {
        match self.call(
            Method::GET,
            &format!("feedback/known?key={}", encode(key)),
            None,
        ) {
            Ok(known) => Ok(Some(known)),
            Err(error) if error.class == ErrorClass::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Records files added to the caller's own sent report
    /// (mitcad-cloud#194), as [`Api::create_report`] does a report:
    /// uploaded and submitted the same way.
    pub fn add_issue_files(&self, issue: &str, body: &Value) -> Result<FeedbackReport> {
        self.call(
            Method::POST,
            &format!("feedback/issues/{}/files", segment(issue)?),
            Some(body.clone()),
        )
    }

    /// The reporter's answer to MitCad's team on an issue.
    pub fn comment_issue(&self, issue: &str, text: &str) -> Result<()> {
        let _: Value = self.call(
            Method::POST,
            &format!("feedback/issues/{}/comments", segment(issue)?),
            Some(json!({"text": text})),
        )?;
        Ok(())
    }

    /// Me Too on an issue: a vote, a subscription and the masked
    /// diagnostics as a private occurrence.
    pub fn me_too(&self, issue: &str, body: &Value) -> Result<()> {
        let _: Value = self.call(
            Method::POST,
            &format!("feedback/issues/{}/me-too", segment(issue)?),
            Some(body.clone()),
        )?;
        Ok(())
    }
}

// The app as an identity (mitcad-cloud#36, the `identity` module).
impl Api {
    /// The account's notices, newest first (`unread`: only those not read):
    /// the service's page (`items`, `unread`).
    pub fn notifications(&self, unread: bool) -> Result<Value> {
        let path = if unread {
            "notifications?unread=true&limit=100"
        } else {
            "notifications?limit=100"
        };
        self.call(Method::GET, path, None)
    }

    /// Marks notices read (`{"ids": [...]}` or `{"all": true}`); the unread
    /// count after it.
    pub fn read_notifications(&self, body: &Value) -> Result<Value> {
        self.call(Method::POST, "notifications/read", Some(body.clone()))
    }

    /// One page of the account's activity (mitcad#2347): `path` is
    /// `activity` with its query ([`crate::activity::ActivityQuery::path`]).
    pub fn activity(&self, path: &str) -> Result<crate::activity::ActivityPage> {
        self.call(Method::GET, path, None)
    }

    /// Marks activity entries read (`{"ids": [...]}` or `{"all": true}`);
    /// the feed's unread count after it.
    pub fn read_activity(&self, body: &Value) -> Result<Value> {
        self.call(Method::POST, "activity/read", Some(body.clone()))
    }

    /// The one-time web sign-in link (`url`, `expires_at`), opening `next`
    /// (a path on the site) after.
    pub fn web_link(&self, next: Option<&str>) -> Result<Value> {
        let body = next.map_or_else(|| json!({}), |next| json!({"next": next}));
        self.call(Method::POST, "account/web-link", Some(body))
    }
}

/// An id or hash as one path segment: only the characters ids and hashes
/// have (a service's id is never trusted to stay in its segment).
pub(crate) fn segment(id: &str) -> Result<&str> {
    if !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Ok(id)
    } else {
        Err(CloudError::invalid("not an id of MitCad Cloud"))
    }
}

/// Percent-encoding of a query value.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A form body (`application/x-www-form-urlencoded`).
pub(crate) fn form(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}
