// SPDX-License-Identifier: MIT
//! Votes on and reports of the Community library's components (mitcad#1962;
//! the service's mitcad-cloud#12, `api/openapi.yaml` tags `libraries` and
//! `moderation`): a component's page with its votes, the account's own vote
//! and its open reports; a vote up, down or taken back, one per account;
//! and a report of what is wrong with it, which a person reads.
//!
//! The page is public and a report needs no account: their calls go
//! without a sign-in, or with the account's
//! ([`crate::community::public`]). A vote needs an account, and the
//! service refuses one on a library of one's own, by an account whose
//! e-mail address is not verified and by a new account, each in its own
//! words.
//!
//! The JSON commands (`core/model-api/src/reference/linked-designs.md`,
//! "Votes and reports of Community components"): `library_component`,
//! `library_component_vote` and `library_component_report`.

use reqwest::Method;
use reqwest::blocking::Response;
use serde_json::{Value, json};

use crate::community::{has_account, json_of, public, public_request};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, failure, segment};
use crate::libraries::{in_service_words, library_segment, needed, text};
use crate::session;

/// What a report may say is wrong (the service's reasons for a component).
pub const REPORT_REASONS: [&str; 9] = [
    "wrong_dimensions",
    "broken",
    "wrong_rows",
    "licence",
    "copyright",
    "trademark",
    "spam",
    "illegal",
    "other",
];
/// The longest text of a report.
const MAX_DETAILS: usize = 4000;

/// `GET /libraries/{ref}/components/{key}`: the component's page, with
/// `ups`, `downs`, `my_vote` (0 without an account) and `open_reports`.
pub fn component(service: &Service, library: &str, component: &str) -> Result<Value> {
    public(
        service,
        &format!(
            "libraries/{}/components/{}",
            library_segment(library)?,
            segment(component)?
        ),
        json_of,
    )
}

/// `PUT /libraries/{ref}/components/{key}/vote`: up (1), down (-1) or the
/// vote taken back (0); answers `ups`, `downs`, `score` and `my_vote`.
pub fn vote(service: &Service, library: &str, component: &str, value: i64) -> Result<Value> {
    if !(-1..=1).contains(&value) {
        return Err(CloudError::invalid(
            "a vote is up (1), down (-1) or taken back (0)",
        ));
    }
    let path = format!(
        "libraries/{}/components/{}/vote",
        library_segment(library)?,
        segment(component)?
    );
    if !has_account(service) {
        return Err(CloudError::new(
            ErrorClass::SignedOut,
            "voting needs a MitCad Cloud account",
        ));
    }
    session::with_api(service, |api| api.put_json(&path, &json!({"value": value}))).map_err(
        |error| {
            in_service_words(
                error,
                &["own_library", "email_unverified", "account_too_new"],
            )
        },
    )
}

/// The report the command asks for as the service takes it
/// (`ReportCreate`), checked before anything is sent. `account`: sent with
/// an account, whose name and address the service knows.
fn report_body(command: &Value, account: bool) -> Result<Value> {
    let library = library_segment(needed(command, "library")?)?;
    let component = segment(needed(command, "component")?)?;
    let reason = needed(command, "reason")?;
    if !REPORT_REASONS.contains(&reason) {
        return Err(CloudError::invalid(
            "choose what is wrong with the component",
        ));
    }
    if command["good_faith"].as_bool() != Some(true) {
        return Err(CloudError::invalid(
            "confirm that you believe in good faith that the report is accurate and complete",
        ));
    }
    let details = text(command, "details").unwrap_or("");
    if details.chars().count() > MAX_DETAILS {
        return Err(CloudError::invalid(
            "keep the details under 4,000 characters",
        ));
    }
    let mut body = json!({"kind": "component", "ref": format!("{library}/{component}"),
                          "reason": reason, "details": details, "good_faith": true});
    if reason == "wrong_dimensions" {
        let mut part = json!({});
        for field in ["row", "dimension", "standard_value", "model_value"] {
            if let Some(value) = text(command, field) {
                part[field] = json!(value);
            }
        }
        body["part"] = part;
    }
    if !account {
        let (name, email) = (text(command, "name"), text(command, "email"));
        if reason == "copyright" && (name.is_none() || email.is_none()) {
            return Err(CloudError::invalid(
                "a copyright notice needs your name and e-mail address, so that the uploader can answer it",
            ));
        }
        for (field, value) in [("name", name), ("email", email)] {
            if let Some(value) = value {
                body[field] = json!(value);
            }
        }
    }
    Ok(body)
}

/// An answer without a body.
fn received(response: Response) -> Result<()> {
    if response.status().is_success() {
        Ok(())
    } else {
        Err(failure(response))
    }
}

/// `POST /reports` on a component.
fn report(service: &Service, command: &Value) -> Result<Value> {
    let account = has_account(service);
    let body = report_body(command, account)?;
    public_request(service, Method::POST, "reports", Some(&body), received)
        .map_err(|error| in_service_words(error, &["bad_request"]))?;
    Ok(json!({"sent": true, "with_account": account}))
}

/// The JSON commands of the components' votes and reports.
pub(crate) fn command(name: &str, command: &Value) -> Result<Value> {
    let service = Service::parse(needed(command, "service")?)?;
    match name {
        "library_component" => component(
            &service,
            needed(command, "library")?,
            needed(command, "component")?,
        ),
        "library_component_vote" => {
            let value = command
                .get("value")
                .and_then(Value::as_i64)
                .ok_or_else(|| CloudError::invalid("the command needs \"value\""))?;
            vote(
                &service,
                needed(command, "library")?,
                needed(command, "component")?,
                value,
            )
        }
        "library_component_report" => report(&service, command),
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(more: &Value) -> Value {
        let mut command = json!({"library": "example-bolts", "component": "hex-bolt",
                                 "reason": "wrong_dimensions", "good_faith": true});
        for (key, value) in more.as_object().expect("an object") {
            command[key] = value.clone();
        }
        command
    }

    #[test]
    fn a_report_names_the_component_and_the_dimension() {
        let body = report_body(
            &asked(
                &json!({"row": " M5x16 ", "dimension": "k", "standard_value": "3.5 mm",
                           "model_value": "", "details": "Measured on the model.",
                           "name": "Ada", "email": "ada@example.invalid"}),
            ),
            true,
        )
        .unwrap();
        assert_eq!(
            body,
            json!({"kind": "component", "ref": "example-bolts/hex-bolt",
                   "reason": "wrong_dimensions", "details": "Measured on the model.",
                   "good_faith": true,
                   "part": {"row": "M5x16", "dimension": "k", "standard_value": "3.5 mm"}}),
            "an account's name and address are not sent again"
        );
        // The dimension belongs to wrong dimensions alone.
        let broken = report_body(&asked(&json!({"reason": "broken", "row": "M5"})), true).unwrap();
        assert!(broken.get("part").is_none(), "{broken}");
    }

    #[test]
    fn a_report_that_is_not_complete_is_refused_in_words() {
        let refused = |more: Value, account: bool| report_body(&asked(&more), account).unwrap_err();
        assert_eq!(
            refused(json!({"reason": "ugly"}), true).message,
            "choose what is wrong with the component"
        );
        assert!(
            refused(json!({"good_faith": false}), true)
                .message
                .contains("good faith")
        );
        assert!(
            refused(json!({"details": "x".repeat(4001)}), true)
                .message
                .contains("4,000")
        );
        assert!(refused(json!({"library": "../accounts"}), true).class == ErrorClass::Invalid);
        assert!(refused(json!({"component": "a/b"}), true).class == ErrorClass::Invalid);
        // A copyright notice without an account needs a name and address.
        assert!(
            refused(json!({"reason": "copyright", "name": "Ada"}), false)
                .message
                .contains("e-mail address")
        );
        assert!(report_body(&asked(&json!({"reason": "copyright"})), true).is_ok());
        let body = report_body(
            &asked(&json!({"reason": "copyright", "name": "Ada", "email": "ada@example.invalid"})),
            false,
        )
        .unwrap();
        assert_eq!(body["email"], "ada@example.invalid");
    }
}
