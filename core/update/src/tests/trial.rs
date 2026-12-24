// SPDX-License-Identifier: MIT
//! Trial manifests (mitcad#5973): never a release's, never another
//! channel's; what a channel's answer offers a running trial; a release
//! that came out after the trial.

use mitcad_appinfo::TrialKind;
use serde_json::{Value, json};

use super::*;

const TRIAL: &[u8] = b"a trial package of MitCad, for the tests";
const VERSION: &str = "0.95.0-simulation.20261221.2";
const RUNNING: &str = "0.95.0-simulation.20261221.1";

fn trial_manifest(version: &str, file: &TempFile, signer: &SigningKey) -> TrialManifest {
    let asset = sign_trial_file("simulation", version, "linux-x64", &file.0, signer).unwrap();
    TrialManifest {
        format: TRIAL_MANIFEST_FORMAT,
        channel: "simulation".into(),
        version: version.into(),
        kind: TrialKind::Prerelease,
        date: "2026-12-21".into(),
        expires: "2027-01-20".into(),
        base: "0.94.0".into(),
        assets: BTreeMap::from([("linux-x64".to_string(), asset)]),
    }
}

fn answer(manifest: &str, version: &str) -> Vec<u8> {
    json!({
        "build": {"id": "b1", "version": version, "kind": "prerelease", "commit": "",
                  "notes": "Loads on faces.", "platform": "linux-x64"},
        "manifest": manifest,
        "running": {"state": "published"},
    })
    .to_string()
    .into_bytes()
}

fn day(date: &str) -> i64 {
    parse_date(date).unwrap()
}

fn offered(answer: &[u8], signer: &SigningKey, current: &str, skipped: &str, on: &str) -> Value {
    let offer = trial_check_on(
        answer,
        &public_key(signer),
        "simulation",
        current,
        "linux-x64",
        skipped,
        day(on),
    )
    .unwrap();
    serde_json::from_str(&offer).unwrap()
}

#[test]
fn a_trial_manifest_and_its_file_verify() {
    let signer = key("trial");
    let file = TempFile::new("trial-valid.AppImage", TRIAL);
    let signed = trial_manifest(VERSION, &file, &signer).signed(&signer);
    let public = public_key(&signer);
    verify_trial_download(
        signed.as_bytes(),
        &public,
        "simulation",
        "linux-x64",
        &file.0,
    )
    .unwrap();
    // Another file, another platform.
    let other = TempFile::new("trial-other.AppImage", b"something else");
    for (platform, path) in [("linux-x64", &other.0), ("windows-x64", &file.0)] {
        assert!(matches!(
            verify_trial_download(signed.as_bytes(), &public, "simulation", platform, path),
            Err(UpdateError::TrialFile(_))
        ));
    }
    // No key built in, or another one.
    assert_eq!(
        verify_trial_download(signed.as_bytes(), "", "simulation", "linux-x64", &file.0),
        Err(UpdateError::NoTrialKey)
    );
    assert_eq!(
        TrialManifest::read(signed.as_bytes(), &keys(&key("release")), "simulation"),
        Err(UpdateError::TrialSignature)
    );
}

#[test]
fn a_trial_never_passes_for_a_release_or_another_channel() {
    // The same key on both sides: the contexts alone keep them apart.
    let signer = key("one key");
    let trusted = keys(&signer);
    let file = TempFile::new("trial-apart.AppImage", TRIAL);
    let trial = trial_manifest(VERSION, &file, &signer);
    let signed_trial = trial.signed(&signer);
    assert_eq!(
        Manifest::read(signed_trial.as_bytes(), &trusted),
        Err(UpdateError::ManifestSignature)
    );
    let release = manifest("0.95.0", &file, &signer).signed(&signer);
    assert_eq!(
        TrialManifest::read(release.as_bytes(), &trusted, "simulation"),
        Err(UpdateError::TrialSignature)
    );
    assert!(matches!(
        TrialManifest::read(signed_trial.as_bytes(), &trusted, "assembly"),
        Err(UpdateError::Manifest(_))
    ));

    // A file's signature neither: put into a release manifest, or into a
    // manifest of another channel, it does not verify.
    let asset = &trial.assets["linux-x64"];
    let mut release = manifest(VERSION, &file, &signer);
    release.assets = BTreeMap::from([(
        "linux-x64".to_string(),
        Asset {
            url: "https://example.invalid/trial".into(),
            size: asset.size,
            sha256: asset.sha256.clone(),
            signature: asset.signature.clone(),
        },
    )]);
    assert!(matches!(
        release.verify_file("linux-x64", &file.0, &trusted),
        Err(UpdateError::File(_))
    ));
    let mut moved = trial.clone();
    moved.channel = "assembly".into();
    moved.version = VERSION.replace("simulation", "assembly");
    assert!(matches!(
        moved.verify_file("linux-x64", &file.0, &trusted),
        Err(UpdateError::TrialFile(_))
    ));
}

#[test]
fn the_built_in_release_keys_do_not_hold_the_trial_key() {
    let lines = |text: &str| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_lowercase)
            .collect()
    };
    let release = lines(include_str!("../../../../packaging/update-key.txt"));
    let trial = lines(include_str!("../../../../packaging/trial-key.txt"));
    assert!(!release.is_empty());
    assert!(trial.iter().all(|key| !release.contains(key)));
    // The key of the UI tests' stand-in service is in neither.
    let test = "07b0271005ab4a0394f591f3e53afac5c482af9ce347a443c203d1d96acae5eb";
    assert!(!release.iter().chain(&trial).any(|key| key == test));
    TrustedKeys::parse(&trial.join(" ")).unwrap();
}

#[test]
fn trial_versions_order_by_day_and_number_and_before_their_release() {
    for (newer, older) in [
        (VERSION, RUNNING),
        ("0.95.0-simulation.20261221.10", VERSION),
        (
            "0.95.0-simulation.20261222.1",
            "0.95.0-simulation.20261221.10",
        ),
        (
            "0.96.0-simulation.20261221.1",
            "0.95.0-simulation.20261230.1",
        ),
        ("0.95.0", "0.95.0-simulation.20261230.1"),
        ("0.95.0-simulation.20261221.1", "0.94.3"),
    ] {
        assert!(is_newer(newer, older).unwrap(), "{newer} > {older}");
        assert!(!is_newer(older, newer).unwrap(), "{older} < {newer}");
    }
}

#[test]
fn a_channel_offers_its_newer_build() {
    let signer = key("trial");
    let file = TempFile::new("trial-offer.AppImage", TRIAL);
    let signed = trial_manifest(VERSION, &file, &signer).signed(&signer);
    let answer = answer(&signed, VERSION);

    let offer = offered(&answer, &signer, RUNNING, "", "2026-12-22");
    assert_eq!(offer["status"], "available");
    assert_eq!(offer["build"], "b1");
    assert_eq!(offer["version"], VERSION);
    assert_eq!(offer["kind"], "prerelease");
    assert_eq!(offer["base"], "0.94.0");
    assert_eq!(offer["notes"], "Loads on faces.");
    assert_eq!(offer["asset"]["size"], TRIAL.len());
    assert_eq!(offer["running"]["state"], "published");
    // The manifest as it was signed, for the check of the download.
    assert_eq!(offer["manifest"], signed.as_str());

    let status = |current, skipped, on| offered(&answer, &signer, current, skipped, on);
    assert_eq!(status(RUNNING, VERSION, "2026-12-22")["status"], "skipped");
    assert_eq!(status(VERSION, "", "2026-12-22")["status"], "current");
    // Never back to an older build, nor to one whose time is over.
    assert_eq!(
        status("0.95.0-simulation.20261222.1", "", "2026-12-22")["status"],
        "current"
    );
    let late = status(RUNNING, "", "2027-03-01");
    assert_eq!(late["status"], "current");
    assert_eq!(late["expired"], true);
}

#[test]
fn a_channel_without_a_build_and_a_withdrawn_one() {
    let signer = key("trial");
    let empty = br#"{"build": null, "manifest": null, "running": {"state": "withdrawn", "reason": "It loses loads."}}"#;
    let offer = offered(empty, &signer, RUNNING, "", "2026-12-22");
    assert_eq!(offer["status"], "current");
    assert_eq!(offer["version"], "");
    assert_eq!(offer["running"]["state"], "withdrawn");
    assert_eq!(offer["running"]["reason"], "It loses loads.");
}

#[test]
fn a_channel_answer_that_does_not_hold_is_refused() {
    let signer = key("trial");
    let file = TempFile::new("trial-refused.AppImage", TRIAL);
    let good = trial_manifest(VERSION, &file, &signer);
    let check = |answer: &[u8]| {
        trial_check_on(
            answer,
            &public_key(&signer),
            "simulation",
            RUNNING,
            "linux-x64",
            "",
            day("2026-12-22"),
        )
    };
    // The answer names another version than the signed manifest.
    let signed = good.signed(&signer);
    assert!(matches!(
        check(&answer(&signed, "0.95.0-simulation.20261221.3")),
        Err(UpdateError::Manifest(_))
    ));
    assert!(matches!(check(b"<html>"), Err(UpdateError::Manifest(_))));
    // Signed, but not a manifest this version takes.
    let change = |edit: &dyn Fn(&mut TrialManifest)| {
        let mut manifest = good.clone();
        edit(&mut manifest);
        manifest.signed(&signer)
    };
    for signed in [
        change(&|m| m.format = 2),
        change(&|m| m.version = "0.95.0".into()),
        change(&|m| m.base = RUNNING.into()),
        change(&|m| m.expires = "2026-12-20".into()),
        change(&|m| m.expires = "soon".into()),
        change(&|m| m.assets.get_mut("linux-x64").unwrap().name = "../trial".into()),
        change(&|m| m.assets.get_mut("linux-x64").unwrap().size = 0),
        change(&|m| m.assets.get_mut("linux-x64").unwrap().sha256 = "00".into()),
    ] {
        assert!(matches!(
            check(&answer(&signed, VERSION)),
            Err(UpdateError::Manifest(_))
        ));
    }
}

#[test]
fn a_release_since_the_trial() {
    let newer = |release, base| release_since_trial(release, base, RUNNING).unwrap();
    assert!(newer("0.94.1", "0.94.0"));
    assert!(newer("0.95.0", "0.94.0"));
    assert!(!newer("0.94.0", "0.94.0"));
    // The base not known: only a release above the trial itself.
    assert!(!newer("0.94.1", ""));
    assert!(newer("0.95.0", ""));
    // A pre-release is no release.
    assert!(!newer("0.96.0-rc.1", "0.94.0"));
    assert!(release_since_trial("x", "", RUNNING).is_err());
}
