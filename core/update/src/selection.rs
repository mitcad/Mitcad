// SPDX-License-Identifier: MIT
//! Which release a check offers when a release's downloads come out at
//! different times (mitcad#3460, `docs/updates.md`): a newer release can be
//! out while the download for this platform is published only with an
//! earlier one, possibly after the newer one. A check therefore reads the
//! manifests of the releases newer than the running version, the highest
//! first, and offers the first that is an install candidate: eligible for
//! the channel, newer than the running version, in a valid manifest that
//! has not expired, with a download for this build's platform. When none
//! is, it tells what the newest of them offers, as a check of that one
//! manifest did before (a release without a download here, or an expired
//! one).
//!
//! The application fetches; nothing here opens a connection. It reads the
//! list of releases with [`release_candidates`] and feeds the manifests in
//! that order to a [`ReleaseSelection`] until [`ReleaseSelection::done`].

use std::cmp::Ordering;

use semver::Version;

use super::{
    Channel, Manifest, Result, TrustedKeys, UpdateError, listed_releases, offer_of, parse_version,
    today,
};

/// The most manifests a check reads from the list of releases: a computer
/// far behind does not fetch every release's manifest each day.
pub const MAX_CANDIDATES: usize = 10;

/// The manifest addresses a check reads, the highest version first, from
/// GitHub's list of releases (`GET /repos/{owner}/{repo}/releases`): the
/// releases that are not drafts, have an `update-manifest.json` and are
/// newer than `current`; on [`Channel::Stable`] only those that are neither
/// marked a pre-release nor have a pre-release version. `below`, when not
/// empty, keeps only versions lower than it (the stable channel has read
/// the latest release's manifest already). At most [`MAX_CANDIDATES`].
///
/// With `below` empty and no release newer, the highest release of the
/// channel alone, so that its manifest tells the running version it is up
/// to date; an error when the channel has no release with a manifest at
/// all. With `below` set, an empty list then.
pub fn release_candidates(
    releases: &[u8],
    current: &str,
    channel: Channel,
    below: &str,
) -> Result<Vec<String>> {
    let current = parse_version(current)?;
    let below = if below.trim().is_empty() {
        None
    } else {
        Some(parse_version(below)?)
    };
    let mut eligible: Vec<(Version, String)> = listed_releases(releases)?
        .into_iter()
        .filter(|release| {
            channel == Channel::Prerelease
                || (!release.prerelease && release.version.pre.is_empty())
        })
        .map(|release| (release.version, release.manifest_url))
        .collect();
    // The highest first; the list's order among equal versions.
    eligible.sort_by(|a, b| b.0.cmp_precedence(&a.0));
    let newer: Vec<String> = eligible
        .iter()
        .filter(|(version, _)| version.cmp_precedence(&current) == Ordering::Greater)
        .filter(|(version, _)| {
            below
                .as_ref()
                .is_none_or(|below| version.cmp_precedence(below) == Ordering::Less)
        })
        .take(MAX_CANDIDATES)
        .map(|(_, url)| url.clone())
        .collect();
    if !newer.is_empty() || below.is_some() {
        return Ok(newer);
    }
    eligible
        .into_iter()
        .next()
        .map(|(_, url)| vec![url])
        .ok_or_else(|| UpdateError::Manifest("no release has an update manifest".into()))
}

/// The choice among the manifests of several releases (mitcad#3460), fed
/// the highest version first: the first install candidate is the offer;
/// without one, the offer of the newest manifest read that has a newer
/// version (else of the first manifest read). A manifest that does not
/// verify, or is not one this version reads, is no candidate.
pub struct ReleaseSelection {
    keys: TrustedKeys,
    current: String,
    platform: String,
    channel: Channel,
    skipped: String,
    today: i64,
    newest_version: Option<String>,
    first: Option<(String, Vec<u8>)>,
    first_newer: Option<(String, Vec<u8>)>,
    chosen: Option<(String, Vec<u8>)>,
}

impl ReleaseSelection {
    /// A choice for version `current` of `platform` (the manifest's name of
    /// this build's platform, empty for none) on `channel`, `skipped` the
    /// version the user skipped (or empty), today by this computer's clock;
    /// `keys` as [`TrustedKeys::parse`] takes them.
    pub fn new(
        keys: &str,
        current: &str,
        platform: &str,
        channel: Channel,
        skipped: &str,
    ) -> Result<Self> {
        Self::new_on(keys, current, platform, channel, skipped, today())
    }

    /// [`ReleaseSelection::new`] on the day `today` (days since 1970-01-01).
    pub fn new_on(
        keys: &str,
        current: &str,
        platform: &str,
        channel: Channel,
        skipped: &str,
        today: i64,
    ) -> Result<Self> {
        parse_version(current)?;
        Ok(ReleaseSelection {
            keys: TrustedKeys::parse(keys)?,
            current: current.to_string(),
            platform: platform.to_string(),
            channel,
            skipped: skipped.to_string(),
            today,
            newest_version: None,
            first: None,
            first_newer: None,
            chosen: None,
        })
    }

    /// Reads and verifies the next manifest and returns what it offers on
    /// its own (the JSON of [`super::check`], for the log). An error for a
    /// manifest that does not verify or is invalid: it is no candidate, and
    /// the next one can be read.
    pub fn read(&mut self, data: &[u8]) -> Result<String> {
        let manifest = Manifest::read(data, &self.keys)?;
        let offer = offer_of(
            &manifest,
            &self.current,
            &self.platform,
            self.channel,
            &self.skipped,
            self.today,
        )?;
        if self.newest_version.is_none() {
            self.newest_version = Some(manifest.version.clone());
        }
        let kept = || (offer.json.clone(), data.to_vec());
        if self.first.is_none() {
            self.first = Some(kept());
        }
        if offer.newer && self.first_newer.is_none() {
            self.first_newer = Some(kept());
        }
        if offer.candidate && self.chosen.is_none() {
            self.chosen = Some(kept());
        }
        Ok(offer.json)
    }

    /// An install candidate was read: no further manifest can change the
    /// offer.
    pub fn done(&self) -> bool {
        self.chosen.is_some()
    }

    /// A manifest read had a version newer than the running one on the
    /// channel (with or without a download, expired or not).
    pub fn found_newer(&self) -> bool {
        self.first_newer.is_some()
    }

    /// The version of the first manifest read, or empty.
    pub fn newest_version(&self) -> &str {
        self.newest_version.as_deref().unwrap_or("")
    }

    fn offered(&self) -> Option<&(String, Vec<u8>)> {
        self.chosen
            .as_ref()
            .or(self.first_newer.as_ref())
            .or(self.first.as_ref())
    }

    /// The offer (the JSON of [`super::check`]): the first install
    /// candidate, else the newest manifest with a newer version, else the
    /// first manifest read; None when no manifest was read.
    pub fn offer(&self) -> Option<&str> {
        self.offered().map(|(json, _)| json.as_str())
    }

    /// The offer's manifest as received, which the download is verified
    /// with again; empty when no manifest was read.
    pub fn offered_manifest(&self) -> &[u8] {
        self.offered().map_or(&[], |(_, data)| data.as_slice())
    }
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
