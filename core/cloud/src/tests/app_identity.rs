// SPDX-License-Identifier: MIT
//! The app's version and platform on every request (mitcad#2354; the
//! service's `docs/app-identity.md` §9): the shared client's default
//! headers carry a well-formed `X-MitCad-App` and User-Agent, and the
//! version and platform are sanitised to the contract.

use reqwest::header::USER_AGENT;

use crate::http::{APP_HEADER, default_headers, sanitized_platform, sanitized_version};

/// `<version> (<platform>)` as the contract has it.
fn well_formed(value: &str) -> bool {
    let Some((version, rest)) = value.split_once(" (") else {
        return false;
    };
    let Some(platform) = rest.strip_suffix(')') else {
        return false;
    };
    version.starts_with(|c: char| c.is_ascii_digit())
        && version.len() <= 32
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
        && !platform.is_empty()
        && platform.len() <= 32
        && platform
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

#[test]
fn default_headers_name_the_app() {
    let headers = default_headers();
    let app = headers
        .get(APP_HEADER)
        .expect("X-MitCad-App")
        .to_str()
        .expect("ASCII");
    assert!(well_formed(app), "X-MitCad-App: {app}");
    let platform = format!(
        "({}-{})",
        std::env::consts::OS.to_ascii_lowercase(),
        std::env::consts::ARCH.to_ascii_lowercase()
    );
    assert!(app.ends_with(&platform), "X-MitCad-App: {app}");
    let agent = headers
        .get(USER_AGENT)
        .expect("User-Agent")
        .to_str()
        .expect("ASCII");
    assert_eq!(agent, format!("MitCad/{app}"));
}

#[test]
fn version_is_sanitised() {
    assert_eq!(sanitized_version("0.72.0").as_deref(), Some("0.72.0"));
    assert_eq!(
        sanitized_version(" 0.72.0-rc.1+abc ").as_deref(),
        Some("0.72.0-rc.1+abc")
    );
    // Characters the contract does not take are left out (no header
    // injection through a line break).
    assert_eq!(
        sanitized_version("0.72.0\r\nX-Other: 1").as_deref(),
        Some("0.72.0X-Other1")
    );
    assert_eq!(
        sanitized_version(&"1".repeat(40)).map(|v| v.len()),
        Some(32)
    );
    assert_eq!(sanitized_version("v0.72.0"), None);
    assert_eq!(sanitized_version(""), None);
}

#[test]
fn platform_is_sanitised() {
    assert_eq!(sanitized_platform("linux", "x86_64"), "linux-x86_64");
    assert_eq!(sanitized_platform("macOS", "AArch64"), "macos-aarch64");
    assert_eq!(sanitized_platform("os/2", "x 86"), "os2-x86");
    assert_eq!(sanitized_platform(&"a".repeat(40), "x86_64").len(), 32);
}
