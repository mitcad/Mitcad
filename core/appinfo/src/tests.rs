// SPDX-License-Identifier: MIT
//! The identity file: every field checked, a bad one refused as a whole.
//! One test makes the process a trial, so the others do not ask for the
//! process's version.

use serde_json::{Value, json};

use super::*;

fn file() -> Value {
    json!({
        "format": 1,
        "channel": "simulation",
        "version": "0.95.0-simulation.20261221.1",
        "kind": "prerelease",
        "commit": "0123456789abcdef0123456789abcdef01234567",
        "branch": "features/simulation",
        "service": "production",
    })
}

fn read(file: &Value, test_service: bool) -> Result<TrialIdentity, IdentityError> {
    parse(file.to_string().as_bytes(), test_service)
}

fn with(name: &str, value: Value) -> Value {
    let mut file = file();
    file[name] = value;
    file
}

#[test]
fn a_whole_file_is_read() {
    let identity = read(&file(), false).unwrap();
    assert_eq!(identity.channel, "simulation");
    assert_eq!(identity.version, "0.95.0-simulation.20261221.1");
    assert_eq!(identity.kind, TrialKind::Prerelease);
    assert_eq!(identity.branch, "features/simulation");
    assert_eq!(identity.service.address(), "https://cloud.mitcad.org");
    assert_eq!(identity.stored_name(), "MitCad Trial simulation");

    let staging = read(&with("service", json!("staging")), false).unwrap();
    assert_eq!(
        staging.service.address(),
        "https://cloud-staging.mitcad.org"
    );
    let untested = read(&with("kind", json!("untested")), false).unwrap();
    assert_eq!(untested.kind.name(), "untested");
}

#[test]
fn a_bad_field_refuses_the_whole_file() {
    for (name, values, expected) in [
        (
            "channel",
            vec![
                "",
                "Simulation",
                "1sim",
                "sim ulation",
                "../sim",
                "simulatión",
            ],
            IdentityError::Channel,
        ),
        (
            "version",
            vec![
                "",
                "0.95.0",
                "0.95-simulation.20261221.1",
                "00.95.0-simulation.20261221.1",
                "0.95.0-other.20261221.1",
                "0.95.0-simulation.20261321.1",
                "0.95.0-simulation.20260230.1",
                "0.95.0-simulation.20261221",
                "0.95.0-simulation.20261221.01",
                "0.95.0-simulation.20261221.1+x",
                "0.95.0-simulation.20261221.1\n",
            ],
            IdentityError::Version,
        ),
        (
            "commit",
            vec!["", "012345", "0123456G", "0123456 "],
            IdentityError::Commit,
        ),
        (
            "branch",
            vec!["", "a branch", "a\"b"],
            IdentityError::Branch,
        ),
        (
            "service",
            vec![
                "",
                "Production",
                "https://cloud.mitcad.org",
                "loopback:8080",
                "test",
            ],
            IdentityError::Service,
        ),
    ] {
        for value in values {
            assert_eq!(
                read(&with(name, json!(value)), false),
                Err(expected.clone()),
                "{name} {value:?}"
            );
        }
    }
    assert_eq!(
        read(&with("format", json!(2)), false),
        Err(IdentityError::Format(2))
    );
    for bad in [
        with("kind", json!("release")),
        with("extra", json!("x")),
        with("channel", json!(null)),
    ] {
        assert!(matches!(
            read(&bad, false),
            Err(IdentityError::Unreadable(_))
        ));
    }
    let mut missing = file();
    missing.as_object_mut().unwrap().remove("commit");
    assert!(matches!(
        read(&missing, false),
        Err(IdentityError::Unreadable(_))
    ));
    assert!(matches!(
        parse(b"", false),
        Err(IdentityError::Unreadable(_))
    ));
    assert_eq!(
        parse(&vec![b' '; MAX_IDENTITY_SIZE + 1], false),
        Err(IdentityError::TooLarge)
    );
}

#[test]
fn the_stand_in_service_needs_the_test_hooks() {
    let loopback = with("service", json!("loopback:8080"));
    assert_eq!(read(&loopback, false), Err(IdentityError::Service));
    assert_eq!(
        read(&loopback, true).unwrap().service.address(),
        "http://127.0.0.1:8080"
    );
    for bad in [
        "loopback:",
        "loopback:0",
        "loopback:70000",
        "loopback:080",
        "loopback:80@example.invalid",
    ] {
        assert_eq!(
            read(&with("service", json!(bad)), true),
            Err(IdentityError::Service),
            "{bad}"
        );
    }
}

#[test]
fn a_trial_gives_the_process_its_version_and_name() {
    assert!(trial().is_none());
    assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    assert_eq!(stored_name(), "Mitcad");

    assert!(set_trial(read(&file(), false).unwrap()));
    assert_eq!(version(), "0.95.0-simulation.20261221.1");
    assert_eq!(program(), "MitCad 0.95.0-simulation.20261221.1");
    assert_eq!(stored_name(), "MitCad Trial simulation");
    // Once for the process.
    let other = read(
        &with("version", json!("0.95.0-simulation.20261222.1")),
        false,
    )
    .unwrap();
    assert!(!set_trial(other));
    assert_eq!(trial().unwrap().version, "0.95.0-simulation.20261221.1");
}
