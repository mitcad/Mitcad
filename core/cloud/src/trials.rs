// SPDX-License-Identifier: MIT
//! A trial version's channel (mitcad#5973, the service's mitcad-cloud#164;
//! `api/openapi.yaml`, `/app/channels`): the channel's newest build with its
//! signed manifest and what became of the running build, the consent to
//! untested builds, and a short-lived address of a build's file.
//!
//! Only an account's own sign-in reads a channel: without a sign-in, or
//! with the app's own identity, nothing is sent. A refusal the person can
//! do something about is a `state` of the answer, not an error, so that the
//! application says it in words: `signed_out`, `installation`,
//! `not_member`, `closed`, `terms` (with the `page` that has them),
//! `terms_unset`, `untested_consent`, `withdrawn` (with the `reason`) and
//! `gone`.
//!
//! The manifest is not verified here: the application does it with the
//! trial key (`mitcad_update::trial_check`).
//!
//! The JSON commands (`core/model-api/src/reference/documents.md`, "MitCad
//! Cloud: a trial version's channel"): `trial_manifest`, `trial_consent`
//! and `trial_link`.

use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, encode};
use crate::session;

/// The service's page of the trial channels and their terms.
const TRIALS_PAGE: &str = "/account/trials";

/// Why nothing is sent, as an answer's state.
fn not_an_account(service: &Service) -> Option<Value> {
    if !session::info(service).signed_in {
        return Some(json!({"state": "signed_out"}));
    }
    session::is_key_session(service).then(|| json!({"state": "installation"}))
}

/// A page of the service: the path it named, else the trials' page; never
/// an address elsewhere.
fn page(service: &Service, named: Option<&str>) -> String {
    let path = named
        .filter(|path| path.starts_with('/') && !path.starts_with("//") && !path.contains('\\'))
        .unwrap_or(TRIALS_PAGE);
    format!("{}{path}", service.address)
}

/// A refusal as an answer's state; None for a failure that is an error.
/// `build`: the request was for one build of the channel.
fn refusal(service: &Service, error: &CloudError, build: bool) -> Option<Value> {
    let details = error.detail.as_ref().and_then(|d| d.get("details"));
    let detail = |name: &str| details.and_then(|d| d.get(name)).and_then(Value::as_str);
    Some(match error.code().unwrap_or("") {
        "insufficient_scope" | "no_account" => json!({"state": "installation"}),
        "channel_closed" => json!({"state": "closed"}),
        "trial_terms" => json!({"state": "terms", "page": page(service, detail("page"))}),
        "trial_terms_unset" => json!({"state": "terms_unset"}),
        "untested_consent" => json!({"state": "untested_consent"}),
        "build_withdrawn" => {
            json!({"state": "withdrawn", "reason": detail("reason").unwrap_or("")})
        }
        "file_gone" => json!({"state": "gone"}),
        _ => match error.class {
            ErrorClass::SignedOut => json!({"state": "signed_out"}),
            // Removed while the file was asked for, or the build is no
            // longer published: the next check tells which.
            ErrorClass::NotFound if build => json!({"state": "gone"}),
            ErrorClass::NotFound => json!({"state": "not_member"}),
            _ => return None,
        },
    })
}

/// The answer, or the refusal's state.
fn settled(service: &Service, answer: Result<Value>, build: bool) -> Result<Value> {
    match answer {
        Ok(value) => Ok(value),
        Err(error) => refusal(service, &error, build).ok_or(error),
    }
}

/// The channel's newest build for `platform` and what became of the build
/// `running`: `{"state": "ok", "answer": …}` with the service's answer.
pub fn manifest(service: &Service, channel: &str, platform: &str, running: &str) -> Result<Value> {
    if let Some(state) = not_an_account(service) {
        return Ok(state);
    }
    let path = format!(
        "app/channels/{}/manifest?platform={}&running={}",
        encode(channel),
        encode(platform),
        encode(running)
    );
    let answer = session::with_api(service, |api| api.get_json(&path))
        .map(|answer| json!({"state": "ok", "answer": answer}));
    settled(service, answer, false)
}

/// The member's one consent to untested builds of the channel.
pub fn consent(service: &Service, channel: &str) -> Result<Value> {
    if let Some(state) = not_an_account(service) {
        return Ok(state);
    }
    let path = format!("app/channels/{}/untested-consent", encode(channel));
    let answer = session::with_api(service, |api| api.post_json(&path, &json!({})))
        .map(|_| json!({"state": "ok"}));
    settled(service, answer, false)
}

/// The address of a build's file, good for a few minutes: `{"state": "ok",
/// "url", "size", "sha256"}`. An address on another server is refused.
pub fn link(service: &Service, channel: &str, build: &str, platform: &str) -> Result<Value> {
    if let Some(state) = not_an_account(service) {
        return Ok(state);
    }
    let path = format!(
        "app/channels/{}/builds/{}/files/{}/link",
        encode(channel),
        encode(build),
        encode(platform)
    );
    let answer = session::with_api(service, |api| api.post_json(&path, &json!({})));
    let answer = answer.and_then(|answer| {
        let base = service.url("")?;
        let url = answer["url"]
            .as_str()
            .and_then(|url| base.join(url).ok())
            .filter(|url| url.origin() == base.origin())
            .ok_or_else(|| {
                CloudError::new(
                    ErrorClass::Other,
                    "MitCad Cloud gave no usable address for the file",
                )
            })?;
        Ok(
            json!({"state": "ok", "url": url.as_str(), "size": answer["size"],
                  "sha256": answer["sha256"]}),
        )
    });
    settled(service, answer, true)
}

fn text<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| CloudError::invalid(format!("the command needs {name}")))
}

/// `trial_manifest`, `trial_consent` and `trial_link`.
pub fn command(name: &str, command: &Value) -> Result<Value> {
    let service = Service::parse(text(command, "service")?)?;
    let channel = text(command, "channel")?;
    if !mitcad_appinfo::valid_channel(channel) {
        return Err(CloudError::invalid("not the name of a trial channel"));
    }
    match name {
        "trial_manifest" => manifest(
            &service,
            channel,
            text(command, "platform")?,
            text(command, "running")?,
        ),
        "trial_consent" => consent(&service, channel),
        "trial_link" => link(
            &service,
            channel,
            text(command, "build")?,
            text(command, "platform")?,
        ),
        _ => Err(CloudError::invalid(format!(
            "not a trial channel's command: {name}"
        ))),
    }
}
