// SPDX-License-Identifier: MIT
//! The choice among releases whose downloads come out at different times
//! (mitcad#3460): a running version N, releases N+1 and N+2, the macOS
//! download of N+1 published after N+2 or before it, N+2 with downloads for
//! other platforms only; both Mac architectures; the stable channel's
//! eligibility, the pre-release channel's order, the installed version as
//! the floor, expired and invalid manifests, and skipped versions.

use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};

use super::super::*;

const ARM: &str = "macos-arm64";
const INTEL: &str = "macos-x64";
const WINDOWS: &str = "windows-x64";
const LINUX: &str = "linux-x64";

/// The day the tests run on (2026-12-05), and a last day before it by more
/// than the clock tolerance, and one after it.
fn day(text: &str) -> i64 {
    parse_date(text).unwrap()
}
const TODAY: &str = "2026-12-05";
const LONG_EXPIRED: &str = "2026-11-01";
const VALID_UNTIL: &str = "2027-03-01";

fn release_key() -> SigningKey {
    SigningKey::from_bytes(&Sha256::digest(b"selection release").into())
}

fn other_key() -> SigningKey {
    SigningKey::from_bytes(&Sha256::digest(b"selection other").into())
}

fn public() -> String {
    public_key(&release_key())
}

/// A download of `version` for `platform`, signed as the release tool
/// signs one (no file needed: the statement names its size and digest).
fn asset(version: &str, platform: &str, key: &SigningKey) -> Asset {
    let sha256 = to_hex(&Sha256::digest(format!("{version} {platform}").as_bytes()));
    let size = 1000;
    Asset {
        url: format!("https://example.invalid/v{version}/mitcad-{version}-{platform}.bin"),
        size,
        signature: sign(
            key,
            file_statement(version, platform, size, &sha256).as_bytes(),
        ),
        sha256,
    }
}

/// The signed manifest of `version` with downloads for `platforms`, good
/// until `expires`.
fn signed_with(version: &str, platforms: &[&str], expires: &str, key: &SigningKey) -> Vec<u8> {
    Manifest {
        format: MANIFEST_FORMAT,
        version: version.into(),
        date: "2026-10-06".into(),
        expires: Some(expires.into()),
        notes: format!("https://example.invalid/releases/tag/v{version}"),
        assets: platforms
            .iter()
            .map(|platform| (platform.to_string(), asset(version, platform, key)))
            .collect(),
        browser: Vec::new(),
    }
    .signed(key)
    .into_bytes()
}

fn signed(version: &str, platforms: &[&str]) -> Vec<u8> {
    signed_with(version, platforms, VALID_UNTIL, &release_key())
}

fn selection(platform: &str, channel: Channel, skipped: &str) -> ReleaseSelection {
    ReleaseSelection::new_on(&public(), "0.80.0", platform, channel, skipped, day(TODAY)).unwrap()
}

/// Feeds the manifests the highest first until the choice is made, as the
/// application does, and returns the offer and how many were read.
fn choose(selection: &mut ReleaseSelection, manifests: &[&[u8]]) -> (serde_json::Value, usize) {
    let mut read = 0;
    for manifest in manifests {
        read += 1;
        let _ = selection.read(manifest);
        if selection.done() {
            break;
        }
    }
    let offer = serde_json::from_str(selection.offer().expect("an offer")).unwrap();
    (offer, read)
}

fn manifest_url(version: &str) -> String {
    format!("https://example.invalid/v{version}/update-manifest.json")
}

/// GitHub's list of releases: (tag, draft, pre-release) with a manifest
/// each, in the list's order.
fn list(releases: &[(&str, bool, bool)]) -> Vec<u8> {
    let entries: Vec<serde_json::Value> = releases
        .iter()
        .map(|(tag, draft, prerelease)| {
            serde_json::json!({
                "tag_name": format!("v{tag}"),
                "draft": draft,
                "prerelease": prerelease,
                "assets": [
                    {"name": "update-manifest.json", "browser_download_url": manifest_url(tag)},
                    {"name": format!("mitcad-{tag}-windows-x64.exe"),
                     "browser_download_url": format!("https://example.invalid/v{tag}/setup.exe")}
                ]
            })
        })
        .collect();
    serde_json::to_vec(&entries).unwrap()
}

#[test]
fn a_mac_download_added_to_an_earlier_release_is_offered() {
    // N+2 is out for Windows and Linux; N+1 had no Mac download when N+2
    // came out.
    let releases = list(&[
        ("0.82.0", false, false),
        ("0.81.0", false, false),
        ("0.80.0", false, false),
    ]);
    assert_eq!(
        release_candidates(&releases, "0.80.0", Channel::Stable, "").unwrap(),
        vec![manifest_url("0.82.0"), manifest_url("0.81.0")]
    );
    let n2 = signed("0.82.0", &[WINDOWS, LINUX]);
    let n1_before = signed("0.81.0", &[WINDOWS, LINUX]);
    let mut before = selection(ARM, Channel::Stable, "");
    let (offer, read) = choose(&mut before, &[&n2, &n1_before]);
    // No candidate: the newest release is told, without a download (the
    // notice "no download for macOS yet", Release Notes and Later).
    assert_eq!(read, 2);
    assert!(!before.done());
    assert!(before.found_newer());
    assert_eq!(offer["version"], "0.82.0");
    assert_eq!(offer["status"], "available");
    assert!(offer["asset"].is_null(), "{offer}");
    assert_eq!(before.offered_manifest(), n2.as_slice());

    // The Mac disk image and its manifest entry added to N+1 later.
    let n1 = signed("0.81.0", &[WINDOWS, LINUX, ARM]);
    let mut later = selection(ARM, Channel::Stable, "");
    let (offer, read) = choose(&mut later, &[&n2, &n1]);
    assert_eq!(read, 2);
    assert!(later.done());
    assert_eq!(offer["status"], "available");
    assert_eq!(offer["version"], "0.81.0");
    assert_eq!(
        offer["notes"],
        "https://example.invalid/releases/tag/v0.81.0"
    );
    assert_eq!(
        offer["asset"]["url"],
        "https://example.invalid/v0.81.0/mitcad-0.81.0-macos-arm64.bin"
    );
    assert_eq!(later.newest_version(), "0.82.0");
    // The offer stays tied to N+1's manifest: the download is verified
    // with it, for this platform.
    assert_eq!(later.offered_manifest(), n1.as_slice());
    let read_back = Manifest::read(later.offered_manifest(), &keys_of(&release_key())).unwrap();
    assert_eq!(read_back.version, "0.81.0");
    let entry = &read_back.assets[ARM];
    assert!(keys_of(&release_key()).verifies(
        file_statement("0.81.0", ARM, entry.size, &entry.sha256).as_bytes(),
        &entry.signature
    ));
    // The Mac download was there before N+2 came out: the same choice.
    let mut published_first = selection(ARM, Channel::Stable, "");
    assert_eq!(
        choose(&mut published_first, &[&n2, &n1]).0["version"],
        "0.81.0"
    );

    // Once N+2's Mac download is published, a later check offers N+2 and
    // reads no further manifest.
    let n2_with_mac = signed("0.82.0", &[WINDOWS, LINUX, ARM]);
    let mut newest = selection(ARM, Channel::Stable, "");
    let (offer, read) = choose(&mut newest, &[&n2_with_mac, &n1]);
    assert_eq!(read, 1);
    assert_eq!(offer["version"], "0.82.0");
    assert_eq!(newest.offered_manifest(), n2_with_mac.as_slice());
}

fn keys_of(key: &SigningKey) -> TrustedKeys {
    TrustedKeys::parse(&public_key(key)).unwrap()
}

#[test]
fn each_mac_architecture_gets_its_own_download() {
    // N+2 carries only the Intel disk image, N+1 both.
    let n2_intel = signed("0.82.0", &[WINDOWS, INTEL]);
    let n1 = signed("0.81.0", &[WINDOWS, ARM, INTEL]);
    let (offer, _) = choose(&mut selection(ARM, Channel::Stable, ""), &[&n2_intel, &n1]);
    assert_eq!(offer["version"], "0.81.0");
    assert_eq!(
        offer["asset"]["url"],
        "https://example.invalid/v0.81.0/mitcad-0.81.0-macos-arm64.bin"
    );
    let (offer, read) = choose(
        &mut selection(INTEL, Channel::Stable, ""),
        &[&n2_intel, &n1],
    );
    assert_eq!((offer["version"].as_str(), read), (Some("0.82.0"), 1));
    assert_eq!(
        offer["asset"]["url"],
        "https://example.invalid/v0.82.0/mitcad-0.82.0-macos-x64.bin"
    );
    // The other way round: only Apple Silicon in N+2.
    let n2_arm = signed("0.82.0", &[WINDOWS, ARM]);
    let (offer, _) = choose(&mut selection(INTEL, Channel::Stable, ""), &[&n2_arm, &n1]);
    assert_eq!(offer["version"], "0.81.0");
    assert_eq!(
        offer["asset"]["url"],
        "https://example.invalid/v0.81.0/mitcad-0.81.0-macos-x64.bin"
    );
    let (offer, _) = choose(&mut selection(ARM, Channel::Stable, ""), &[&n2_arm, &n1]);
    assert_eq!(offer["version"], "0.82.0");
    // A build of no known platform announces only: never a candidate.
    let (offer, read) = choose(&mut selection("", Channel::Stable, ""), &[&n2_arm, &n1]);
    assert_eq!((offer["version"].as_str(), read), (Some("0.82.0"), 2));
    assert!(offer["asset"].is_null());
}

#[test]
fn the_stable_channel_takes_releases_only() {
    let releases = list(&[
        ("0.83.0-beta.1", false, true),
        ("0.82.5", false, true), // marked a pre-release on GitHub
        ("0.84.0", true, false), // a draft
        ("0.82.0", false, false),
        ("0.81.0", false, false),
        ("0.82.0-rc.1", false, false), // a pre-release version, not marked
    ]);
    assert_eq!(
        release_candidates(&releases, "0.80.0", Channel::Stable, "").unwrap(),
        vec![manifest_url("0.82.0"), manifest_url("0.81.0")]
    );
    // A pre-release version in a manifest is no candidate on the stable
    // channel, whatever the list says.
    let beta = signed("0.83.0-beta.1", &[ARM]);
    let n1 = signed("0.81.0", &[ARM]);
    let mut stable = selection(ARM, Channel::Stable, "");
    let (offer, read) = choose(&mut stable, &[&beta, &n1]);
    assert_eq!((offer["version"].as_str(), read), (Some("0.81.0"), 2));
    // The stable channel has read the latest release's manifest: only the
    // releases below it are left.
    assert_eq!(
        release_candidates(&releases, "0.80.0", Channel::Stable, "0.82.0").unwrap(),
        vec![manifest_url("0.81.0")]
    );
    assert_eq!(
        release_candidates(&releases, "0.80.0", Channel::Stable, "0.81.0").unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn the_prerelease_channel_goes_down_by_version() {
    let releases = list(&[
        ("0.82.0-beta.2", false, true),
        ("0.81.0", false, false),
        ("0.82.0-beta.10", false, true),
        ("0.84.0", true, false), // a draft
        ("0.82.0-rc.1", false, true),
        ("0.79.0", false, false),
    ]);
    assert_eq!(
        release_candidates(&releases, "0.80.0", Channel::Prerelease, "").unwrap(),
        vec![
            manifest_url("0.82.0-rc.1"),
            manifest_url("0.82.0-beta.10"),
            manifest_url("0.82.0-beta.2"),
            manifest_url("0.81.0"),
        ]
    );
    // A higher pre-release without the Mac download: the release below it
    // that has one.
    let rc = signed("0.82.0-rc.1", &[WINDOWS]);
    let beta10 = signed("0.82.0-beta.10", &[LINUX]);
    let beta2 = signed("0.82.0-beta.2", &[ARM]);
    let n1 = signed("0.81.0", &[ARM]);
    let (offer, read) = choose(
        &mut selection(ARM, Channel::Prerelease, ""),
        &[&rc, &beta10, &beta2, &n1],
    );
    assert_eq!(
        (offer["version"].as_str(), read),
        (Some("0.82.0-beta.2"), 3)
    );
    assert_eq!(offer["prerelease"], true);
    let (offer, read) = choose(
        &mut selection(ARM, Channel::Prerelease, ""),
        &[&rc, &beta10, &n1],
    );
    assert_eq!((offer["version"].as_str(), read), (Some("0.81.0"), 3));
    assert_eq!(offer["prerelease"], false);
}

#[test]
fn the_installed_version_is_the_floor() {
    let releases = list(&[
        ("0.81.0", false, false),
        ("0.80.0", false, false),
        ("0.79.0", false, false),
        ("0.80.0-beta.1", false, true),
    ]);
    assert_eq!(
        release_candidates(&releases, "0.80.0", Channel::Prerelease, "").unwrap(),
        vec![manifest_url("0.81.0")]
    );
    // Nothing newer: the highest release alone, whose manifest says that
    // the running version is up to date.
    assert_eq!(
        release_candidates(&releases, "0.81.0", Channel::Prerelease, "").unwrap(),
        vec![manifest_url("0.81.0")]
    );
    assert_eq!(
        release_candidates(&releases, "0.81.0", Channel::Stable, "0.81.0").unwrap(),
        Vec::<String>::new()
    );
    // Build metadata does not make a release newer.
    assert_eq!(
        release_candidates(&releases, "0.81.0+local", Channel::Stable, "").unwrap(),
        vec![manifest_url("0.81.0")]
    );
    // An older or equal release with this platform's download is no
    // candidate: never a downgrade.
    let n = signed("0.80.0", &[ARM]);
    let older = signed("0.79.0", &[ARM]);
    let mut current = selection(ARM, Channel::Stable, "");
    let (offer, read) = choose(&mut current, &[&n, &older]);
    assert_eq!(read, 2);
    assert!(!current.done());
    assert!(!current.found_newer());
    assert_eq!(offer["status"], "current");
    assert_eq!(offer["version"], "0.80.0");
    // No release with a manifest at all.
    assert!(release_candidates(b"[]", "0.80.0", Channel::Prerelease, "").is_err());
    assert!(release_candidates(b"[]", "0.80.0", Channel::Stable, "0.81.0").is_ok());
    assert!(release_candidates(&releases, "main", Channel::Stable, "").is_err());
    // A computer far behind reads at most MAX_CANDIDATES manifests.
    let many: Vec<String> = (1..=30).map(|minor| format!("1.{minor}.0")).collect();
    let entries: Vec<(&str, bool, bool)> =
        many.iter().map(|v| (v.as_str(), false, false)).collect();
    let candidates = release_candidates(&list(&entries), "0.80.0", Channel::Stable, "").unwrap();
    assert_eq!(candidates.len(), MAX_CANDIDATES);
    assert_eq!(candidates[0], manifest_url("1.30.0"));
}

#[test]
fn expired_and_invalid_manifests_are_no_candidates() {
    let n1 = signed("0.81.0", &[ARM]);
    // N+2 with the Mac download, but its manifest has expired.
    let expired = signed_with("0.82.0", &[ARM], LONG_EXPIRED, &release_key());
    let (offer, read) = choose(&mut selection(ARM, Channel::Stable, ""), &[&expired, &n1]);
    assert_eq!((offer["version"].as_str(), read), (Some("0.81.0"), 2));
    assert_eq!(offer["expired"], false);
    // Signed with another key, or changed after signing.
    let foreign = signed_with("0.82.0", &[ARM], VALID_UNTIL, &other_key());
    let tampered = String::from_utf8(signed("0.82.0", &[ARM]))
        .unwrap()
        .replace("2026-10-06", "2026-10-07")
        .into_bytes();
    for refused in [&foreign, &tampered] {
        let mut choice = selection(ARM, Channel::Stable, "");
        assert_eq!(choice.read(refused), Err(UpdateError::ManifestSignature));
        assert!(choice.offer().is_none());
        assert!(choice.offered_manifest().is_empty());
        assert_eq!(choice.newest_version(), "");
        choice.read(&n1).unwrap();
        assert!(choice.done());
        assert_eq!(choice.offered_manifest(), n1.as_slice());
    }
    assert!(
        selection(ARM, Channel::Stable, "")
            .read(b"not a manifest")
            .is_err()
    );
    // No candidate at all: the newest newer release as it is, here the
    // expired one, announced to a manual check without Install.
    let n1_windows = signed("0.81.0", &[WINDOWS]);
    let (offer, _) = choose(
        &mut selection(ARM, Channel::Stable, ""),
        &[&foreign, &expired, &n1_windows],
    );
    assert_eq!(offer["version"], "0.82.0");
    assert_eq!(offer["status"], "current");
    assert_eq!(offer["expired"], true);
    // Without a release key nothing is read.
    let mut keyless =
        ReleaseSelection::new_on("", "0.80.0", ARM, Channel::Stable, "", day(TODAY)).unwrap();
    assert_eq!(keyless.read(&n1), Err(UpdateError::NoReleaseKey));
    assert!(ReleaseSelection::new_on("junk", "0.80.0", ARM, Channel::Stable, "", 0).is_err());
    assert!(ReleaseSelection::new_on(&public(), "main", ARM, Channel::Stable, "", 0).is_err());
}

#[test]
fn skip_this_version_applies_to_the_chosen_release() {
    let n2 = signed("0.82.0", &[WINDOWS]);
    let n1 = signed("0.81.0", &[ARM]);
    // The chosen N+1 skipped: told as skipped (an automatic check stays
    // quiet, a manual one says so).
    let (offer, _) = choose(&mut selection(ARM, Channel::Stable, "0.81.0"), &[&n2, &n1]);
    assert_eq!(offer["version"], "0.81.0");
    assert_eq!(offer["status"], "skipped");
    // N+2 skipped while it had no download here: N+1 is still offered.
    let (offer, _) = choose(&mut selection(ARM, Channel::Stable, "0.82.0"), &[&n2, &n1]);
    assert_eq!(offer["version"], "0.81.0");
    assert_eq!(offer["status"], "available");
    // N+2 skipped with its download: the choice stays N+2, nothing older
    // is offered instead.
    let n2_with_mac = signed("0.82.0", &[ARM]);
    let (offer, read) = choose(
        &mut selection(ARM, Channel::Stable, "0.82.0"),
        &[&n2_with_mac, &n1],
    );
    assert_eq!((offer["version"].as_str(), read), (Some("0.82.0"), 1));
    assert_eq!(offer["status"], "skipped");
}
