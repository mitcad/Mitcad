// SPDX-License-Identifier: MIT
//! The service's JSON objects (`api/openapi.yaml`, `components/schemas`),
//! the fields the client uses. Unknown fields are ignored and optional ones
//! default, so a newer service still answers an older MitCad.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A role on a resource, lowest first (plan's roles: Viewer sees the
/// viewer mesh only, Reader opens the design, Editor saves versions and
/// takes the edit lock, Manager grants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Viewer,
    Reader,
    Commenter,
    Editor,
    Manager,
}

impl Role {
    pub fn can_read(self) -> bool {
        self >= Role::Reader
    }

    pub fn can_edit(self) -> bool {
        self >= Role::Editor
    }

    pub fn can_manage(self) -> bool {
        self == Role::Manager
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Reader => "reader",
            Role::Commenter => "commenter",
            Role::Editor => "editor",
            Role::Manager => "manager",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Space,
    Folder,
    Project,
    File,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    #[serde(default)]
    pub email: String,
    pub display_name: String,
    #[serde(default)]
    pub personal_space_id: String,
    /// `installation` (made by the app's key, no e-mail address) or
    /// `ordinary` (mitcad-cloud#36); "" from a service before it.
    #[serde(default)]
    pub kind: String,
    /// The token has the installation's scopes only (a key sign-in).
    #[serde(default)]
    pub limited: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    /// `personal` or `organisation`.
    pub kind: String,
    pub name: String,
    pub root_id: String,
    #[serde(default)]
    pub role: Option<Role>,
}

/// A space root, folder, project or file. An entry the caller cannot read
/// has only its id, kind and name, and `access` null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resource {
    pub id: String,
    pub kind: ResourceKind,
    pub name: String,
    #[serde(default)]
    pub space_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub restricted: bool,
    #[serde(default)]
    pub access: Option<Role>,
    #[serde(default)]
    pub head_version_id: Option<String>,
    /// A project's licence (an SPDX id), None for none.
    #[serde(default)]
    pub licence: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    /// A project kept private (mitcad#2336): in a personal space only with
    /// Pro; projects there are public otherwise. Absent from a service
    /// before it: public.
    #[serde(default)]
    pub private: bool,
    /// A project's tags (mitcad-cloud#52) or a design's, a file whose path
    /// ends in `.mitcad` (mitcad-cloud#55); none from a service before them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// A project's description (mitcad-cloud#55): Markdown as written, its
    /// page's in the Community; empty for none and from a service before it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourcePage {
    pub items: Vec<Resource>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobRef {
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub file_id: String,
    pub number: u64,
    #[serde(default)]
    pub parent_version_id: Option<String>,
    pub content: BlobRef,
    #[serde(default)]
    pub blob_refs: Vec<BlobRef>,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub author_id: String,
    #[serde(default)]
    pub author_name: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VersionPage {
    pub items: Vec<Version>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissingBlob {
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub upload_url: Option<String>,
    #[serde(default)]
    pub upload_headers: Option<serde_json::Map<String, Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissingBlobs {
    /// `api` (PUT through the API) or `presigned` (PUT to `upload_url`,
    /// then commit).
    pub upload_mode: String,
    pub missing: Vec<MissingBlob>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    pub file_id: String,
    pub holder_id: String,
    pub holder_name: String,
    #[serde(default)]
    pub client: Option<String>,
    /// `active` or `idle`.
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub acquired_at: String,
    #[serde(default)]
    pub renewed_at: String,
    #[serde(default)]
    pub idle_seconds: u64,
    #[serde(default)]
    pub poll_seconds: u64,
    #[serde(default)]
    pub stale_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockRequest {
    pub id: String,
    pub file_id: String,
    pub requester_id: String,
    pub requester_name: String,
    #[serde(default)]
    pub message: Option<String>,
    /// `sent`, `received`, `keep` or `declined`.
    pub state: String,
    #[serde(default)]
    pub answer_message: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockState {
    pub file_id: String,
    #[serde(default)]
    pub lock: Option<Lock>,
    #[serde(default)]
    pub requests: Vec<LockRequest>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessReason {
    /// `grant`, `space_owner` or `organisation_admin`.
    pub kind: String,
    pub role: Role,
    #[serde(default)]
    pub grant_id: Option<String>,
    #[serde(default)]
    pub resource_id: Option<String>,
    #[serde(default)]
    pub resource_name: Option<String>,
    #[serde(default)]
    pub inherited: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessEntry {
    pub subject_kind: String,
    #[serde(default)]
    pub subject_id: Option<String>,
    #[serde(default)]
    pub subject_name: Option<String>,
    pub role: Role,
    #[serde(default)]
    pub reasons: Vec<AccessReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessReport {
    pub resource_id: String,
    #[serde(default)]
    pub restricted_at: Option<String>,
    pub entries: Vec<AccessEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grant {
    pub id: String,
    pub resource_id: String,
    pub subject_kind: String,
    #[serde(default)]
    pub subject_id: Option<String>,
    #[serde(default)]
    pub subject_name: Option<String>,
    pub role: Role,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub used_bytes: u64,
    #[serde(default)]
    pub limit_bytes: Option<u64>,
    /// The space's plan (spaces only).
    #[serde(default)]
    pub plan: Option<String>,
}

/// The caller's plan and its personal space's storage (`GET /usage`,
/// mitcad#2336): the Start page's groups and the usage on their headers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountUsage {
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub personal_space_id: Option<String>,
    #[serde(default)]
    pub personal_space: Option<Usage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    pub expires_in: u64,
    pub refresh_token: String,
}

/// The answer of a key sign-in and of an installation's registration
/// (mitcad-cloud#36): an access token without a refresh token, and the
/// account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeySignIn {
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    pub expires_in: u64,
    #[serde(default)]
    pub scope: String,
    pub account: Account,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventTicket {
    pub ticket: String,
}

/// An event of the live stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// `version.created`, `lock.acquired`, `lock.renewed`, `lock.released`,
    /// `lock.requested`, `lock.answered`, `resource.changed`,
    /// `resource.deleted`, `subscribed` or `error`; `notification.created`
    /// (every stream, for its own account: `resource_id` is the account) is
    /// a new notice or activity entry (mitcad#2347).
    #[serde(rename = "type")]
    pub kind: String,
    pub resource_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub lock: Option<LockState>,
}
