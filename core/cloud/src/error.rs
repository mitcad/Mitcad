// SPDX-License-Identifier: MIT
//! What went wrong, in classes the application tells apart, and a message
//! in words. The service's own `message` is plain text too (the API's
//! rule), but the application words what it shows by the class; the
//! service's `code` and `details` stay in [`CloudError::detail`] for
//! agents and logs.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The kinds of failure the application tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    /// Not signed in to this service on this computer.
    SignedOut,
    /// The sign-in has ended (expired or revoked): sign in again.
    SignInEnded,
    /// The service cannot be reached (offline, a wrong address, the
    /// service down): saves wait and upload later.
    Network,
    /// It does not exist, or the user cannot see it (the service answers
    /// both alike).
    NotFound,
    /// The user can see it but lacks the role for this.
    Forbidden,
    /// Someone else holds the edit lock.
    Locked,
    /// Saving a version needs the edit lock, and the user holds none.
    LockRequired,
    /// Someone else saved a newer version first (a lost race).
    NotNewest,
    /// The data would not fit in a storage limit.
    QuotaExceeded,
    /// A name that is taken in its folder or project.
    NameTaken,
    /// The service refused the request as not valid.
    BadRequest,
    /// Too many attempts; try again later.
    TooManyRequests,
    /// The browser sign-in did not finish in time.
    TimedOut,
    Cancelled,
    /// A feedback report larger than the service takes (mitcad#1961).
    TooLarge,
    /// Keeping a project private needs MitCad Cloud Pro (the service's
    /// `pro_required`, mitcad#2336).
    ProRequired,
    /// Every project of a personal space is public, from its first save:
    /// the service runs without paid plans, so none may be made private
    /// (the service's `always_public`, mitcad#2386).
    AlwaysPublic,
    /// The library version is a Pro or Enterprise subscriber's, and the
    /// caller has no subscription that covers it (the service's
    /// `subscription_required`, mitcad#6093); the level needed is in the
    /// detail's `details.level`.
    SubscriptionRequired,
    /// The library version is for a newer MitCad than this one
    /// (mitcad#7272): nothing of it is downloaded. The MitCad it needs is in
    /// the detail's `mitcad`, the library's name in its `library`.
    NeedsMitcad,
    /// A working copy or command that is not usable (no working copy at
    /// the folder, a path outside it, a broken state file).
    Invalid,
    Other,
}

/// A failure: its class, a message in words and the service's details.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CloudError {
    pub class: ErrorClass,
    pub message: String,
    /// The service's `code` and `details` (the lock, the limit, the
    /// newest version) when it answered with them; for agents and logs.
    pub detail: Option<Value>,
}

impl CloudError {
    pub fn new(class: ErrorClass, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: Value) -> Self {
        self.detail = Some(detail);
        self
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorClass::Invalid, message)
    }

    pub(crate) fn io(what: &str, error: &std::io::Error) -> Self {
        Self::new(ErrorClass::Other, format!("{what}: {error}"))
    }

    /// The service's error code, when it gave one.
    pub fn code(&self) -> Option<&str> {
        self.detail.as_ref()?.get("code")?.as_str()
    }

    /// Whether the work can wait and be tried again (offline, the service
    /// busy).
    pub fn is_transient(&self) -> bool {
        matches!(
            self.class,
            ErrorClass::Network | ErrorClass::TooManyRequests | ErrorClass::TimedOut
        )
    }
}

impl fmt::Display for CloudError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CloudError {}

pub type Result<T> = std::result::Result<T, CloudError>;
