// SPDX-License-Identifier: MIT
//! Automatic updates for C++ (mitcad#9, `mitcad_update`): the application
//! fetches the release manifest and the download with Qt Network; reading
//! and verifying them, and choosing what is offered, is done here.

use std::path::Path;

use mitcad_update::{Channel, ReleaseSelection, UpdateError};

#[cxx::bridge(namespace = "mitcad::updates")]
mod ffi {
    extern "Rust" {
        /// Reads a manifest file, verifies its signature with `keys` (public
        /// keys in hex, separated by white space; none refuses every
        /// manifest), and tells what it offers version `current` of
        /// `platform` ("windows-x64", "linux-x64") on the channel, the
        /// skipped version (or "") set apart: JSON {"status": "available" |
        /// "skipped" | "current", "version", "date", "expires" (or null),
        /// "expired" (a newer version whose manifest expired: status
        /// "current", mitcad#938), "notes", "prerelease", "asset": {"url",
        /// "size", "sha256", "signature"} or null}.
        fn update_check(
            manifest: &[u8],
            keys: &str,
            current: &str,
            platform: &str,
            prerelease: bool,
            skipped: &str,
        ) -> Result<String>;
        /// Verifies the manifest again, then the downloaded file at `path`
        /// against its download for `platform`: signature, size, SHA-256.
        fn update_verify_download(
            manifest: &[u8],
            keys: &str,
            platform: &str,
            path: &str,
        ) -> Result<()>;
        /// The pre-release channel: the manifest's address from GitHub's
        /// list of releases (the newest that is not a draft).
        fn update_prerelease_manifest_url(releases: &[u8]) -> Result<String>;
        /// Whether `version` is newer than `than`; false when either is no
        /// version.
        fn update_is_newer(version: &str, than: &str) -> bool;
        /// The web browser component (mitcad#1579): reads and verifies a
        /// manifest and tells what it offers for `platform` and the module
        /// interface `abi`, `installed` the installed package's version (or
        /// ""): JSON {"status": "available" | "current" | "abi" | "none",
        /// "expired", "package": {"platform", "abi", "version", "cef",
        /// "fingerprint", "url", "size", "sha256", "signature"} or null,
        /// "abis"}.
        fn update_browser_check(
            manifest: &[u8],
            keys: &str,
            platform: &str,
            abi: u32,
            installed: &str,
        ) -> Result<String>;
        /// Verifies the manifest again, then a downloaded browser package
        /// at `path`: its signature, size and SHA-256.
        fn update_verify_browser_download(
            manifest: &[u8],
            keys: &str,
            platform: &str,
            abi: u32,
            version: &str,
            path: &str,
        ) -> Result<()>;

        /// The choice among releases whose downloads come out at different
        /// times (mitcad#3460): fed the manifests the highest version
        /// first, it offers the first install candidate (newer on the
        /// channel, not expired, with a download for the platform), else
        /// the newest release read as it is.
        type UpdateSelection;
        /// A choice for version `current` of `platform` on the channel,
        /// `keys` and `skipped` as update_check takes them.
        fn update_selection_new(
            keys: &str,
            current: &str,
            platform: &str,
            prerelease: bool,
            skipped: &str,
        ) -> Result<Box<UpdateSelection>>;
        /// Reads and verifies the next manifest and returns what it offers
        /// on its own (update_check's JSON, for the log); an error for a
        /// manifest that is refused, which is no candidate.
        fn read_manifest(self: &mut UpdateSelection, manifest: &[u8]) -> Result<String>;
        /// An install candidate was read: the choice is made.
        fn done(self: &UpdateSelection) -> bool;
        /// A manifest read had a version newer than `current`.
        fn found_newer(self: &UpdateSelection) -> bool;
        /// The version of the first manifest read, or "".
        fn newest_version(self: &UpdateSelection) -> String;
        /// The offer (update_check's JSON), or "" when no manifest was read.
        fn offer(self: &UpdateSelection) -> String;
        /// The offer's manifest as received (the download is verified with
        /// it), or empty.
        fn offered_manifest(self: &UpdateSelection) -> Vec<u8>;
        /// The manifest addresses to read from GitHub's list of releases,
        /// the highest version first: releases newer than `current` that
        /// are eligible for the channel and, when `below` is not "", lower
        /// than it (at most 10). With `below` "" and none newer, the
        /// channel's highest release alone.
        fn update_release_candidates(
            releases: &[u8],
            current: &str,
            prerelease: bool,
            below: &str,
        ) -> Result<Vec<String>>;

        /// The notes of the releases since the installed version
        /// (mitcad#4362): fed the pages of GitHub's list of releases in
        /// order, it gathers the releases above `installed` up to and
        /// including `offered` on the channel.
        type UpdateNotesRange;
        /// A range for the running version `installed` and the offered
        /// version; an error when either is no version.
        fn update_notes_new(
            installed: &str,
            offered: &str,
            prerelease: bool,
        ) -> Result<Box<UpdateNotesRange>>;
        /// Reads the next page of the list; true when the next page is
        /// wanted (an error for a list that is not GitHub's).
        fn read_page(self: &mut UpdateNotesRange, page: &[u8]) -> Result<bool>;
        /// JSON {"releases": [{"version", "date", "page", "body"}], the
        /// highest version first (at most 100), "more" (releases of the
        /// range not shown), "reached" (the installed version was listed)}.
        fn notes(self: &UpdateNotesRange) -> String;
        /// The next page's HTTPS address from a reply's Link header, or "".
        fn update_next_page_url(link: &str) -> String;

        /// Trial versions (mitcad#5973): what a MitCad Cloud channel's
        /// answer offers the running trial, its manifest verified with the
        /// trial key; the JSON of `mitcad_update::trial_check`.
        fn trial_check(
            answer: &[u8],
            keys: &str,
            channel: &str,
            current: &str,
            platform: &str,
            skipped: &str,
        ) -> Result<String>;
        /// Verifies a trial's manifest again, then its downloaded file.
        fn trial_verify_download(
            manifest: &[u8],
            keys: &str,
            channel: &str,
            platform: &str,
            path: &str,
        ) -> Result<()>;
        /// Whether the release has come out since the trial was made:
        /// newer than `base` (the release the channel's newest build was
        /// made from), or than the trial itself when `base` is "".
        fn trial_release_since(release: &str, base: &str, current: &str) -> bool;
    }
}

fn trial_check(
    answer: &[u8],
    keys: &str,
    channel: &str,
    current: &str,
    platform: &str,
    skipped: &str,
) -> Result<String, UpdateError> {
    mitcad_update::trial_check(answer, keys, channel, current, platform, skipped)
}

fn trial_verify_download(
    manifest: &[u8],
    keys: &str,
    channel: &str,
    platform: &str,
    path: &str,
) -> Result<(), UpdateError> {
    mitcad_update::verify_trial_download(manifest, keys, channel, platform, Path::new(path))
}

fn trial_release_since(release: &str, base: &str, current: &str) -> bool {
    mitcad_update::release_since_trial(release, base, current).unwrap_or(false)
}

/// The bridge's handle of a [`mitcad_update::NotesRange`].
pub struct UpdateNotesRange(mitcad_update::NotesRange);

fn update_notes_new(
    installed: &str,
    offered: &str,
    prerelease: bool,
) -> Result<Box<UpdateNotesRange>, UpdateError> {
    mitcad_update::NotesRange::new(installed, offered, channel(prerelease))
        .map(|range| Box::new(UpdateNotesRange(range)))
}

impl UpdateNotesRange {
    fn read_page(&mut self, page: &[u8]) -> Result<bool, UpdateError> {
        self.0.read_page(page)
    }

    fn notes(&self) -> String {
        self.0.to_json()
    }
}

fn update_next_page_url(link: &str) -> String {
    mitcad_update::next_page_url(link).unwrap_or_default()
}

fn channel(prerelease: bool) -> Channel {
    if prerelease {
        Channel::Prerelease
    } else {
        Channel::Stable
    }
}

/// The bridge's handle of a [`ReleaseSelection`].
pub struct UpdateSelection(ReleaseSelection);

fn update_selection_new(
    keys: &str,
    current: &str,
    platform: &str,
    prerelease: bool,
    skipped: &str,
) -> Result<Box<UpdateSelection>, UpdateError> {
    ReleaseSelection::new(keys, current, platform, channel(prerelease), skipped)
        .map(|selection| Box::new(UpdateSelection(selection)))
}

impl UpdateSelection {
    fn read_manifest(&mut self, manifest: &[u8]) -> Result<String, UpdateError> {
        self.0.read(manifest)
    }

    fn done(&self) -> bool {
        self.0.done()
    }

    fn found_newer(&self) -> bool {
        self.0.found_newer()
    }

    fn newest_version(&self) -> String {
        self.0.newest_version().to_string()
    }

    fn offer(&self) -> String {
        self.0.offer().unwrap_or("").to_string()
    }

    fn offered_manifest(&self) -> Vec<u8> {
        self.0.offered_manifest().to_vec()
    }
}

fn update_release_candidates(
    releases: &[u8],
    current: &str,
    prerelease: bool,
    below: &str,
) -> Result<Vec<String>, UpdateError> {
    mitcad_update::release_candidates(releases, current, channel(prerelease), below)
}

fn update_browser_check(
    manifest: &[u8],
    keys: &str,
    platform: &str,
    abi: u32,
    installed: &str,
) -> Result<String, UpdateError> {
    mitcad_update::browser_check(manifest, keys, platform, abi, installed)
}

fn update_verify_browser_download(
    manifest: &[u8],
    keys: &str,
    platform: &str,
    abi: u32,
    version: &str,
    path: &str,
) -> Result<(), UpdateError> {
    mitcad_update::verify_browser_download(manifest, keys, platform, abi, version, Path::new(path))
}

fn update_check(
    manifest: &[u8],
    keys: &str,
    current: &str,
    platform: &str,
    prerelease: bool,
    skipped: &str,
) -> Result<String, UpdateError> {
    mitcad_update::check(
        manifest,
        keys,
        current,
        platform,
        channel(prerelease),
        skipped,
    )
}

fn update_verify_download(
    manifest: &[u8],
    keys: &str,
    platform: &str,
    path: &str,
) -> Result<(), UpdateError> {
    mitcad_update::verify_download(manifest, keys, platform, Path::new(path))
}

fn update_prerelease_manifest_url(releases: &[u8]) -> Result<String, UpdateError> {
    mitcad_update::prerelease_manifest_url(releases)
}

fn update_is_newer(version: &str, than: &str) -> bool {
    mitcad_update::is_newer(version, than).unwrap_or(false)
}
