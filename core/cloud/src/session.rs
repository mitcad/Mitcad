// SPDX-License-Identifier: MIT
//! The signed-in sessions of this process, one per service address: the
//! access token in memory only, refreshed before it expires and once more
//! when the service answers 401.
//!
//! The refresh token is the application's to keep (the system keychain):
//! it gives it at [`resume`] and gets every new one back, because the
//! service rotates them (each refresh returns a new one and reusing an old
//! one revokes the whole chain). Refreshes are serialized per process, so
//! two threads never spend the same refresh token; each rotation has a
//! higher `generation`, so the application keeps the newest even when
//! answers arrive out of order.
//!
//! A session of the app's own identity (mitcad-cloud#36, [`crate::identity`])
//! has no refresh token: its installation key signs a new challenge when
//! the access token expires, and the account it answers with replaces the
//! session's (an account merged into another one has the other's id).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Api, Service};
use crate::types::{Account, KeySignIn, TokenResponse};
use crate::{auth, identity};

/// Refreshed this long before the access token would expire.
const EARLY: Duration = Duration::from_secs(60);

struct Session {
    service: Service,
    access: String,
    expires: Instant,
    credential: Credential,
    account: Account,
    /// A refresh token the application has not been given yet, with its
    /// generation.
    rotated: Option<(String, u64)>,
    generation: u64,
}

/// How a session gets its next access token.
enum Credential {
    /// The OAuth sign-in's refresh token (rotated by each refresh).
    Refresh(String),
    /// The installation key (PKCS#8) of the app's own identity.
    Key(Vec<u8>),
}

/// A new access token: an OAuth refresh's tokens, or a key sign-in's.
enum Renewed {
    Tokens(TokenResponse),
    Key(KeySignIn),
}

static SESSIONS: Mutex<BTreeMap<String, Session>> = Mutex::new(BTreeMap::new());

fn sessions() -> std::sync::MutexGuard<'static, BTreeMap<String, Session>> {
    SESSIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a session shows the application.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionInfo {
    pub service: String,
    pub signed_in: bool,
    pub account: Option<Account>,
    /// The session is the app's own identity (a key sign-in,
    /// mitcad-cloud#36), not an OAuth sign-in.
    pub installation: bool,
}

/// Records a new session from a token answer: the account is read with the
/// new access token. The refresh token is handed to the application at
/// once (generation 1 of the session).
pub(crate) fn start(service: Service, tokens: TokenResponse) -> Result<Account> {
    let api = Api::new(service.clone(), tokens.access_token.clone());
    let account = api.account()?;
    let mut all = sessions();
    let generation = all.get(&service.address).map_or(0, |old| old.generation) + 1;
    all.insert(
        service.address.clone(),
        Session {
            service: service.clone(),
            access: tokens.access_token,
            expires: expiry(tokens.expires_in),
            credential: Credential::Refresh(tokens.refresh_token.clone()),
            account: account.clone(),
            rotated: Some((tokens.refresh_token, generation)),
            generation,
        },
    );
    Ok(account)
}

/// Records a session of the app's own identity from a key sign-in (or a
/// registration): the account comes with the answer; no refresh token
/// goes to the application (it keeps the key instead).
pub(crate) fn start_with_key(service: Service, key: Vec<u8>, signed_in: KeySignIn) -> Account {
    let mut all = sessions();
    let generation = all.get(&service.address).map_or(0, |old| old.generation);
    all.insert(
        service.address.clone(),
        Session {
            service: service.clone(),
            access: signed_in.access_token,
            expires: expiry(signed_in.expires_in),
            credential: Credential::Key(key),
            account: signed_in.account.clone(),
            rotated: None,
            generation,
        },
    );
    signed_in.account
}

/// Whether the session of `service` is the app's own identity (a key
/// sign-in), not an OAuth sign-in.
pub fn is_key_session(service: &Service) -> bool {
    sessions()
        .get(&service.address)
        .is_some_and(|session| matches!(session.credential, Credential::Key(_)))
}

/// The account and the key (PKCS#8) of the session of `service` when it is
/// the app's own identity.
pub(crate) fn key_session(service: &Service) -> Option<(Account, Vec<u8>)> {
    sessions()
        .get(&service.address)
        .and_then(|session| match &session.credential {
            Credential::Key(key) => Some((session.account.clone(), key.clone())),
            Credential::Refresh(_) => None,
        })
}

fn expiry(seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(seconds.clamp(1, 7 * 24 * 3600))
}

/// Signs in again with a stored refresh token (the application's start).
pub fn resume(service: &Service, refresh_token: &str) -> Result<Account> {
    let tokens = auth::refresh(service, refresh_token)?;
    start(service.clone(), tokens)
}

/// Forgets the session and revokes its refresh token at the service (when
/// it can be reached; the token is forgotten either way).
pub fn sign_out(service: &Service) -> bool {
    let session = sessions().remove(&service.address);
    match session {
        Some(session) => {
            if let Credential::Refresh(refresh) = &session.credential {
                auth::revoke(service, refresh);
            }
            true
        }
        None => false,
    }
}

pub fn info(service: &Service) -> SessionInfo {
    let all = sessions();
    let session = all.get(&service.address);
    SessionInfo {
        service: service.address.clone(),
        signed_in: session.is_some(),
        account: session.map(|session| session.account.clone()),
        installation: session
            .is_some_and(|session| matches!(session.credential, Credential::Key(_))),
    }
}

/// The refresh token the application has not stored yet, as the answer's
/// `session` object (`refresh_token`, `generation`), or null.
pub fn take_rotated(service: &Service) -> Value {
    let mut all = sessions();
    match all.get_mut(&service.address).and_then(|s| s.rotated.take()) {
        Some((token, generation)) => json!({"refresh_token": token, "generation": generation}),
        None => Value::Null,
    }
}

/// The API with a fresh access token; refreshes first when it expires
/// soon (`force`: whatever its time, after a 401).
fn api(service: &Service, force: bool, stale: Option<&str>) -> Result<Api> {
    let mut all = sessions();
    let Some(session) = all.get_mut(&service.address) else {
        return Err(CloudError::new(
            ErrorClass::SignedOut,
            "you are not signed in to MitCad Cloud",
        ));
    };
    // Another thread refreshed already since this one's token was refused.
    let refreshed = stale.is_some_and(|stale| stale != session.access);
    if !refreshed && (force || session.expires <= Instant::now() + EARLY) {
        let renewed = match &session.credential {
            Credential::Refresh(refresh) => {
                auth::refresh(&session.service, refresh).map(Renewed::Tokens)
            }
            // The key signs a new challenge; the account may have changed
            // (made ordinary, or merged into another account).
            Credential::Key(key) => identity::key_sign_in(&session.service, key).map(Renewed::Key),
        };
        match renewed {
            Ok(Renewed::Tokens(tokens)) => {
                session.generation += 1;
                session.access = tokens.access_token;
                session.expires = expiry(tokens.expires_in);
                session.credential = Credential::Refresh(tokens.refresh_token.clone());
                session.rotated = Some((tokens.refresh_token, session.generation));
            }
            Ok(Renewed::Key(signed_in)) => {
                session.access = signed_in.access_token;
                session.expires = expiry(signed_in.expires_in);
                session.account = signed_in.account;
            }
            Err(error) if error.class == ErrorClass::SignInEnded => {
                all.remove(&service.address);
                // The service's code stays (`unknown_key`: the key is not
                // registered there any more).
                let mut ended = CloudError::new(
                    ErrorClass::SignInEnded,
                    "your MitCad Cloud sign-in has ended",
                );
                ended.detail = error.detail;
                return Err(ended);
            }
            Err(error) => return Err(error),
        }
    }
    Ok(Api::new(session.service.clone(), session.access.clone()))
}

/// The access token of the session of `service` for a request the
/// application sends itself (a library's picture, mitcad#7304), refreshed
/// as [`with_api`]'s: before it expires, and once `refused`, the one the
/// service answered 401 to, is still the session's.
pub(crate) fn access_token(service: &Service, refused: Option<&str>) -> Result<String> {
    api(service, refused.is_some(), refused).map(|api| api.token().to_owned())
}

/// Runs `call` with the session's API; once more after a refresh when the
/// service refuses the access token.
pub fn with_api<T>(service: &Service, mut call: impl FnMut(&Api) -> Result<T>) -> Result<T> {
    let api_now = api(service, false, None)?;
    match call(&api_now) {
        Err(error) if error.class == ErrorClass::SignInEnded => {
            let again = api(service, true, Some(api_now.token()))?;
            call(&again)
        }
        other => other,
    }
}

/// The signed-in account's id, without the network.
pub fn account_id(service: &Service) -> Option<String> {
    sessions()
        .get(&service.address)
        .map(|session| session.account.id.clone())
}
