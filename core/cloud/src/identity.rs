// SPDX-License-Identifier: MIT
//! The installed app as an identity (mitcad-cloud#36; the service's
//! `docs/app-identity.md` is the contract): reports without registering.
//!
//! - **The key**: an Ed25519 key pair made here (`ring`, RFC 8032), kept
//!   by the application in the system keychain as its PKCS#8 document
//!   (base64url). Its public half (32 raw bytes, base64url) is the
//!   account's way to sign in; the private half never leaves the computer.
//! - **Registering** ([`register`]): at the first "Send without an
//!   account", after the person acted: the bot check (`GET
//!   /auth/challenge`, ALTCHA's proof of work, [`solve_bot_check`]), a
//!   challenge signed with the purpose `register`, `POST
//!   /auth/installations`. The answer is a sign-in.
//! - **Signing in** ([`key_sign_in`]): a challenge signed with the purpose
//!   `signin`, `POST /auth/key-token`: an access token without a refresh
//!   token; a new one is signed when it expires ([`crate::session`]). The
//!   account's `kind` says whether an e-mail address or GitHub made it
//!   ordinary since; after a merge the id is the other account's.
//! - **Notices** (`notices`, `notices_read`): replies and status changes
//!   of the account's reports, without e-mail.
//! - **The one-time web link** (`web_link`): "Open in MitCad Cloud" signed
//!   in, the code in the address's fragment, used once within a minute.
//!
//! The signed message is the UTF-8 of four lines, `mitcad-cloud-key-v1`,
//! the purpose, the service's address without a trailing slash and the
//! challenge, joined by `\n` ([`signed_message`]): a signature for one
//! service never works on another.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use mitcad_vcs::remote::Control;
use reqwest::header::CONTENT_TYPE;
use ring::signature::{Ed25519KeyPair, KeyPair as _};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, answer, client, network};
use crate::session;
use crate::turns;
use crate::types::{Account, KeySignIn};

/// The purposes of a signed challenge.
pub const PURPOSE_REGISTER: &str = "register";
pub const PURPOSE_SIGN_IN: &str = "signin";
/// The first line of every signed message.
const MESSAGE_VERSION: &str = "mitcad-cloud-key-v1";
/// The largest bot check solved (the service's difficulty is far below:
/// a check that asks more is not the service's).
const MAX_BOT_NUMBER: u64 = 100_000_000;
/// The account kind of the app's own identity.
pub const KIND_INSTALLATION: &str = "installation";

/// The bytes the key signs.
pub fn signed_message(purpose: &str, service: &str, challenge: &str) -> Vec<u8> {
    format!(
        "{MESSAGE_VERSION}\n{purpose}\n{}\n{challenge}",
        service.trim_end_matches('/')
    )
    .into_bytes()
}

/// The installation's Ed25519 key.
pub struct InstallationKey {
    pair: Ed25519KeyPair,
    pkcs8: Vec<u8>,
}

impl InstallationKey {
    /// A new key from the system's random generator.
    pub fn generate() -> Result<Self> {
        let document = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .map_err(|_| CloudError::new(ErrorClass::Other, "could not make a key"))?;
        Self::from_pkcs8(document.as_ref())
    }

    pub fn from_pkcs8(pkcs8: &[u8]) -> Result<Self> {
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8)
            .map_err(|_| CloudError::invalid("not an installation key"))?;
        Ok(Self {
            pair,
            pkcs8: pkcs8.to_vec(),
        })
    }

    /// The key as the application keeps it (base64url of its PKCS#8).
    pub fn from_text(text: &str) -> Result<Self> {
        let bytes = URL_SAFE_NO_PAD
            .decode(text.trim())
            .map_err(|_| CloudError::invalid("not an installation key"))?;
        Self::from_pkcs8(&bytes)
    }

    pub fn to_text(&self) -> String {
        URL_SAFE_NO_PAD.encode(&self.pkcs8)
    }

    pub(crate) fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }

    /// The public key: its 32 raw bytes in base64url without padding.
    pub fn public_key(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.pair.public_key().as_ref())
    }

    /// The 64-byte signature of `message`, base64url without padding.
    pub fn sign(&self, message: &[u8]) -> String {
        URL_SAFE_NO_PAD.encode(self.pair.sign(message).as_ref())
    }
}

/// `GET /auth/challenge`: the bot check (mitcad-cloud#35), ALTCHA's format.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct BotChallenge {
    pub enabled: bool,
    #[serde(default)]
    pub algorithm: String,
    #[serde(default)]
    pub challenge: String,
    #[serde(default)]
    pub maxnumber: u64,
    #[serde(default)]
    pub salt: String,
    #[serde(default)]
    pub signature: String,
}

/// Solves a bot check: the number `n` from 0 to `maxnumber` whose
/// lower-case hex SHA-256 of the salt followed by the decimal `n` is the
/// challenge; the solution as the service takes it (base64 of the JSON
/// `{algorithm, challenge, number, salt, signature}`). None when the check
/// is off.
pub fn solve_bot_check(check: &BotChallenge, control: Option<&Control>) -> Result<Option<String>> {
    if !check.enabled {
        return Ok(None);
    }
    let unusable = || CloudError::new(ErrorClass::Other, "the bot check could not be solved");
    if !check.algorithm.eq_ignore_ascii_case("SHA-256") || check.maxnumber > MAX_BOT_NUMBER {
        return Err(unusable());
    }
    let wanted = decode_hex(&check.challenge).ok_or_else(unusable)?;
    let mut text = check.salt.clone().into_bytes();
    let salt_len = text.len();
    for number in 0..=check.maxnumber {
        if number % 20_000 == 0 && control.is_some_and(Control::is_cancelled) {
            return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
        }
        text.truncate(salt_len);
        text.extend_from_slice(number.to_string().as_bytes());
        if ring::digest::digest(&ring::digest::SHA256, &text).as_ref() == wanted.as_slice() {
            let solution = json!({
                "algorithm": check.algorithm,
                "challenge": check.challenge,
                "number": number,
                "salt": check.salt,
                "signature": check.signature,
            });
            return Ok(Some(STANDARD.encode(solution.to_string())));
        }
    }
    Err(unusable())
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() != 64 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// A call without a sign-in, JSON in and out.
fn call<T: DeserializeOwned>(
    service: &Service,
    method: reqwest::Method,
    path: &str,
    body: Option<&Value>,
) -> Result<T> {
    let mut request = client().request(method, service.url(path)?);
    if let Some(body) = body {
        request = request
            .header(CONTENT_TYPE, "application/json")
            .body(body.to_string());
    }
    answer(request.send().map_err(|e| network(&e))?)
}

/// `POST /auth/key-challenge`: a challenge to sign (once, within a minute).
fn key_challenge(service: &Service) -> Result<String> {
    let value: Value = call(service, reqwest::Method::POST, "auth/key-challenge", None)?;
    value
        .get("challenge")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            CloudError::new(
                ErrorClass::Other,
                "MitCad Cloud answered with something MitCad cannot read",
            )
        })
}

/// A key's proof for `purpose`: its public key, a fresh challenge and the
/// signature.
fn proof(service: &Service, key: &InstallationKey, purpose: &str) -> Result<Value> {
    let challenge = key_challenge(service)?;
    let signature = key.sign(&signed_message(purpose, &service.address, &challenge));
    Ok(json!({"public_key": key.public_key(), "challenge": challenge, "signature": signature}))
}

/// Signs in with a key (PKCS#8): a new access token and the account as it
/// is now.
pub(crate) fn key_sign_in(service: &Service, pkcs8: &[u8]) -> Result<KeySignIn> {
    let key = InstallationKey::from_pkcs8(pkcs8)?;
    let body = proof(service, &key, PURPOSE_SIGN_IN)?;
    let mut answer: Result<KeySignIn> = call(
        service,
        reqwest::Method::POST,
        "auth/key-token",
        Some(&body),
    );
    // A challenge that expired on the way (single use, 60 s): once more.
    if answer.as_ref().err().and_then(CloudError::code) == Some("challenge_expired") {
        let body = proof(service, &key, PURPOSE_SIGN_IN)?;
        answer = call(
            service,
            reqwest::Method::POST,
            "auth/key-token",
            Some(&body),
        );
    }
    answer
}

/// Registers a new key: the app's own identity at `service`. The session
/// starts with it; the answer has the account and the key for the
/// application's keychain. One that had to wait for another registration
/// (one a closed window left, mitcad#6498) takes the identity that one
/// made: this computer gets one, not two.
pub fn register(
    service: &Service,
    display_name: Option<&str>,
    control: Option<&Control>,
) -> Result<(Account, InstallationKey)> {
    let turn = turns::take(&["identity", &service.address].join(" "), control)?;
    if turn.waited()
        && let Some((account, key)) = session::key_session(service)
    {
        return Ok((account, InstallationKey::from_pkcs8(&key)?));
    }
    let key = InstallationKey::generate()?;
    let mut attempt = 0;
    loop {
        attempt += 1;
        if let Some(control) = control {
            control.report("Solving the bot check", None);
        }
        let check: BotChallenge = call(service, reqwest::Method::GET, "auth/challenge", None)?;
        let solution = solve_bot_check(&check, control)?;
        if let Some(control) = control {
            control.report("Registering this computer", None);
        }
        let mut body = proof(service, &key, PURPOSE_REGISTER)?;
        if let Some(solution) = solution {
            body["bot_check"] = json!(solution);
        }
        if let Some(name) = display_name.map(str::trim).filter(|n| !n.is_empty()) {
            body["display_name"] = json!(name.chars().take(100).collect::<String>());
        }
        let answer: Result<KeySignIn> = call(
            service,
            reqwest::Method::POST,
            "auth/installations",
            Some(&body),
        );
        match answer {
            Ok(signed_in) => {
                let account =
                    session::start_with_key(service.clone(), key.pkcs8().to_vec(), signed_in);
                return Ok((account, key));
            }
            // The key is there already (an answer lost on the way): sign
            // in with it.
            Err(error) if error.code() == Some("key_registered") => {
                let signed_in = key_sign_in(service, key.pkcs8())?;
                let account =
                    session::start_with_key(service.clone(), key.pkcs8().to_vec(), signed_in);
                return Ok((account, key));
            }
            // A check or a challenge that expired while solving: a new one.
            Err(error)
                if attempt < 2
                    && matches!(error.code(), Some("bot_check_failed" | "challenge_expired")) =>
            {
                continue;
            }
            Err(error) => return Err(registration_failed(error)),
        }
    }
}

/// A failed registration in words: the service's own message (written for
/// people) when it gave one.
fn registration_failed(mut error: CloudError) -> CloudError {
    if let Some(message) = error
        .detail
        .as_ref()
        .and_then(|d| d.get("message"))
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
    {
        error.message = message.to_owned();
    }
    // Refused, not an ended sign-in: nothing was signed in.
    if error.class == ErrorClass::SignInEnded {
        error.class = ErrorClass::BadRequest;
    }
    error
}

/// Signs in with a kept key (the application's start).
pub fn resume(service: &Service, key_text: &str) -> Result<Account> {
    let key = InstallationKey::from_text(key_text)?;
    let signed_in = key_sign_in(service, key.pkcs8())?;
    Ok(session::start_with_key(
        service.clone(),
        key.pkcs8().to_vec(),
        signed_in,
    ))
}

/// The web link's address: absolute, and on the service itself.
fn link_on_service(service: &Service, url: &str) -> Result<String> {
    let absolute = if url.starts_with('/') {
        format!("{}{url}", service.address)
    } else {
        url.to_owned()
    };
    if absolute.starts_with(&format!("{}/", service.address)) {
        Ok(absolute)
    } else {
        Err(CloudError::new(
            ErrorClass::Other,
            "MitCad Cloud answered with a link elsewhere",
        ))
    }
}

/// The JSON commands of the app's identity (reference/documents.md "MitCad Cloud:
/// the app as an identity").
pub(crate) fn command(name: &str, command: &Value, control: Option<&Control>) -> Result<Value> {
    let text = |field: &str| -> Result<String> {
        command
            .get(field)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| CloudError::invalid(format!("the command needs \"{field}\"")))
    };
    let service = Service::parse(&text("service")?)?;
    match name {
        "installation_register" => {
            let display_name = command.get("display_name").and_then(Value::as_str);
            let (account, key) = register(&service, display_name, control)?;
            Ok(json!({"account": account, "installation_key": key.to_text()}))
        }
        "installation_resume" => {
            let account = resume(&service, &text("installation_key")?)?;
            Ok(json!({"account": account}))
        }
        "notices" => {
            let unread = command
                .get("unread")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let page = session::with_api(&service, |api| api.notifications(unread))?;
            let mut items = page
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            // The pages' addresses absolute, as the reports' are.
            for item in &mut items {
                if let Some(link) = item.get("link").and_then(Value::as_str)
                    && link.starts_with('/')
                {
                    item["url"] = json!(format!("{}{link}", service.address));
                }
            }
            Ok(json!({"items": items, "unread": page.get("unread").cloned().unwrap_or(json!(0))}))
        }
        "notices_read" => {
            let ids: Vec<String> = command
                .get("ids")
                .and_then(Value::as_array)
                .map(|ids| {
                    ids.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let all = command.get("all").and_then(Value::as_bool).unwrap_or(false);
            let body = if all {
                json!({"all": true})
            } else {
                json!({"ids": ids})
            };
            let answer = session::with_api(&service, |api| api.read_notifications(&body))?;
            Ok(json!({"unread": answer.get("unread").cloned().unwrap_or(json!(0))}))
        }
        "web_link" => {
            let next = command
                .get("next")
                .and_then(Value::as_str)
                .filter(|n| n.starts_with('/') && !n.starts_with("//"))
                .map(|n| n.chars().take(500).collect::<String>());
            let link = session::with_api(&service, |api| api.web_link(next.as_deref()))?;
            let url = link_on_service(
                &service,
                link.get("url").and_then(Value::as_str).unwrap_or_default(),
            )?;
            Ok(
                json!({"url": url, "expires_at": link.get("expires_at").cloned().unwrap_or(Value::Null)}),
            )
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
    fn the_signed_message_is_the_services() {
        // As the service's TestKeySignature fixes it.
        assert_eq!(
            signed_message("signin", "https://cloud.mitcad.org/", "mck_abc"),
            b"mitcad-cloud-key-v1\nsignin\nhttps://cloud.mitcad.org\nmck_abc".to_vec()
        );
    }

    #[test]
    fn a_key_signs_and_is_kept_as_text() {
        let key = InstallationKey::generate().unwrap();
        let public = URL_SAFE_NO_PAD.decode(key.public_key()).unwrap();
        assert_eq!(public.len(), 32);
        let message = signed_message(PURPOSE_SIGN_IN, "https://cloud.mitcad.org", "c1");
        let signature = URL_SAFE_NO_PAD.decode(key.sign(&message)).unwrap();
        assert_eq!(signature.len(), 64);
        let checker =
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public.clone());
        assert!(checker.verify(&message, &signature).is_ok());
        // Another service, purpose or challenge: not this signature.
        for other in [
            signed_message(PURPOSE_REGISTER, "https://cloud.mitcad.org", "c1"),
            signed_message(PURPOSE_SIGN_IN, "https://cloud-staging.mitcad.org", "c1"),
            signed_message(PURPOSE_SIGN_IN, "https://cloud.mitcad.org", "c2"),
        ] {
            assert!(checker.verify(&other, &signature).is_err());
        }
        // Kept and read again: the same key.
        let again = InstallationKey::from_text(&key.to_text()).unwrap();
        assert_eq!(again.public_key(), key.public_key());
        assert!(InstallationKey::from_text("not a key").is_err());
    }

    #[test]
    fn the_bot_check_is_solved() {
        let salt = "0a1b2c?expires=4102444800&";
        let challenge = crate::workcopy::sha256_hex(format!("{salt}4711").as_bytes());
        let check = BotChallenge {
            enabled: true,
            algorithm: "SHA-256".to_owned(),
            challenge: challenge.clone(),
            maxnumber: 10_000,
            salt: salt.to_owned(),
            signature: "sig".to_owned(),
        };
        let solution = solve_bot_check(&check, None).unwrap().unwrap();
        let payload: Value = serde_json::from_slice(&STANDARD.decode(solution).unwrap()).unwrap();
        assert_eq!(
            payload,
            json!({"algorithm": "SHA-256", "challenge": challenge, "number": 4711,
                   "salt": salt, "signature": "sig"})
        );
        // Off: nothing to solve.
        assert_eq!(
            solve_bot_check(&BotChallenge::default(), None).unwrap(),
            None
        );
        // No number up to the limit: not solved.
        let unsolvable = BotChallenge {
            maxnumber: 100,
            ..check
        };
        assert!(solve_bot_check(&unsolvable, None).is_err());
    }

    #[test]
    fn the_web_link_stays_on_the_service() {
        let service = Service::parse("https://cloud-staging.mitcad.org").unwrap();
        assert_eq!(
            link_on_service(&service, "/auth/app-link#code=mcw_1").unwrap(),
            "https://cloud-staging.mitcad.org/auth/app-link#code=mcw_1"
        );
        assert!(
            link_on_service(
                &service,
                "https://cloud-staging.mitcad.org/auth/app-link?next=%2Ffeedback%2F2#code=mcw_1"
            )
            .is_ok()
        );
        assert!(link_on_service(&service, "https://cloud.mitcad.org/auth/app-link").is_err());
        assert!(link_on_service(&service, "https://cloud-staging.mitcad.org.example/x").is_err());
    }
}
