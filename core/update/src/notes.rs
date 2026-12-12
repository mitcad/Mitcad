// SPDX-License-Identifier: MIT
//! The notes of the releases since the installed version (mitcad#4362,
//! `docs/updates.md`): when a check offers a version more than one release
//! above the installed one, Release Notes shows the notes of every release
//! above the installed version up to and including the offered one, newest
//! first. They come from GitHub's list of releases
//! (`GET /repos/{owner}/{repo}/releases`), read page by page when the
//! button is clicked, not at each check.
//!
//! The application fetches; nothing here opens a connection. It feeds the
//! pages in the list's order to a [`NotesRange`] while
//! [`NotesRange::read_page`] asks for the next one and the reply's `Link`
//! header has one ([`next_page_url`]), then shows [`NotesRange::to_json`].

use std::cmp::Ordering;

use semver::Version;
use serde::{Deserialize, Serialize};

use super::{Channel, Result, UpdateError, https, parse_date, parse_version};

/// The most releases whose notes are shown; older ones are reached through
/// the releases page (the answer's `more`).
pub const MAX_NOTES: usize = 100;

/// The most pages of the list read for one range: a computer far behind
/// (or a development build whose version has no release) does not read
/// the whole list.
pub const MAX_NOTES_PAGES: usize = 5;

/// One release's notes: its version (the tag's, without `v`), its date
/// (`YYYY-MM-DD` of `published_at`, or empty), its page (`html_url` when
/// HTTPS, or empty) and its notes as written (Markdown, or empty; a code
/// fence they leave open is closed).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReleaseNotes {
    pub version: String,
    pub date: String,
    pub page: String,
    pub body: String,
}

/// The releases above `installed` up to and including `offered` on a
/// channel, gathered from the pages of GitHub's list of releases.
pub struct NotesRange {
    installed: Version,
    offered: Version,
    channel: Channel,
    found: Vec<(Version, ReleaseNotes)>,
    pages: usize,
    reached: bool,
    cut: bool,
}

/// What [`NotesRange::to_json`] answers.
#[derive(Serialize)]
struct Answer<'a> {
    releases: Vec<&'a ReleaseNotes>,
    more: bool,
    reached: bool,
}

impl NotesRange {
    /// A range for `installed` (the running version) and `offered` (the
    /// version the check offers); an error when either is no version.
    pub fn new(installed: &str, offered: &str, channel: Channel) -> Result<Self> {
        Ok(Self {
            installed: parse_version(installed)?,
            offered: parse_version(offered)?,
            channel,
            found: Vec::new(),
            pages: 0,
            reached: false,
            cut: false,
        })
    }

    /// Reads the next page of the list. Drafts are left out, pre-releases
    /// (marked so, or with a pre-release version) on [`Channel::Stable`],
    /// and tags that are not versions. True when the next page is wanted:
    /// the page had releases, none at or below the installed version (the
    /// list is newest first), no more than [`MAX_NOTES`] were found and
    /// fewer than [`MAX_NOTES_PAGES`] pages were read.
    pub fn read_page(&mut self, page: &[u8]) -> Result<bool> {
        #[derive(Deserialize)]
        struct Release {
            tag_name: String,
            #[serde(default)]
            draft: bool,
            #[serde(default)]
            prerelease: bool,
            #[serde(default)]
            published_at: Option<String>,
            #[serde(default)]
            html_url: Option<String>,
            #[serde(default)]
            body: Option<String>,
        }
        let releases: Vec<Release> = serde_json::from_slice(page).map_err(|e| {
            UpdateError::Manifest(format!("the list of releases is not GitHub's ({e})"))
        })?;
        self.pages += 1;
        let listed = releases.len();
        for release in releases.into_iter().filter(|release| !release.draft) {
            let Ok(version) = parse_version(&release.tag_name) else {
                continue;
            };
            if version.cmp_precedence(&self.installed) != Ordering::Greater {
                // The list is newest first: the installed version's release,
                // or one below it, ends the range.
                self.reached = true;
                continue;
            }
            let stable = !release.prerelease && version.pre.is_empty();
            if (self.channel == Channel::Stable && !stable)
                || version.cmp_precedence(&self.offered) == Ordering::Greater
                || self
                    .found
                    .iter()
                    .any(|(found, _)| found.cmp_precedence(&version) == Ordering::Equal)
            {
                continue;
            }
            let date = release
                .published_at
                .as_deref()
                .and_then(|at| at.get(..10))
                .filter(|day| parse_date(day).is_some())
                .unwrap_or_default()
                .to_string();
            let page = release
                .html_url
                .filter(|url| https(url))
                .unwrap_or_default();
            let notes = ReleaseNotes {
                version: version.to_string(),
                date,
                page,
                body: closed_fences(&release.body.unwrap_or_default()),
            };
            self.found.push((version, notes));
        }
        let wanted = listed > 0 && !self.reached && self.found.len() <= MAX_NOTES;
        if wanted && self.pages >= MAX_NOTES_PAGES {
            // Stopped before the installed version: older ones are left.
            self.cut = true;
            return Ok(false);
        }
        Ok(wanted)
    }

    /// The releases found, the highest version first, at most
    /// [`MAX_NOTES`].
    pub fn releases(&self) -> Vec<&ReleaseNotes> {
        let mut sorted: Vec<&(Version, ReleaseNotes)> = self.found.iter().collect();
        sorted.sort_by(|a, b| b.0.cmp_precedence(&a.0));
        sorted
            .into_iter()
            .take(MAX_NOTES)
            .map(|(_, notes)| notes)
            .collect()
    }

    /// Releases of the range are not shown: more than [`MAX_NOTES`], or the
    /// pages ran out ([`MAX_NOTES_PAGES`]) before the installed version.
    pub fn more(&self) -> bool {
        self.found.len() > MAX_NOTES || self.cut
    }

    /// The installed version's release, or one below it, was listed.
    pub fn reached(&self) -> bool {
        self.reached
    }

    /// JSON {"releases": [{"version", "date", "page", "body"}], the highest
    /// version first, "more", "reached"}.
    pub fn to_json(&self) -> String {
        serde_json::to_string(&Answer {
            releases: self.releases(),
            more: self.more(),
            reached: self.reached,
        })
        .unwrap_or_default()
    }
}

/// A release's notes with a code fence left open (```` ``` ```` or `~~~`)
/// closed at their end, so that the notes shown after them in one document
/// are not taken into it.
fn closed_fences(body: &str) -> String {
    let mut open: Option<(char, usize)> = None;
    for line in body.lines() {
        let trimmed = line.trim_start_matches(' ');
        if line.len() - trimmed.len() > 3 {
            continue; // indented code, not a fence
        }
        let Some(mark) = trimmed.chars().next().filter(|c| *c == '`' || *c == '~') else {
            continue;
        };
        let run = trimmed.chars().take_while(|c| *c == mark).count();
        if run < 3 {
            continue;
        }
        match open {
            None => open = Some((mark, run)),
            Some((opened, length))
                if opened == mark && run >= length && trimmed[run..].trim().is_empty() =>
            {
                open = None;
            }
            Some(_) => {}
        }
    }
    match open {
        Some((mark, run)) => {
            let ending = if body.ends_with('\n') { "" } else { "\n" };
            format!("{body}{ending}{}\n", mark.to_string().repeat(run))
        }
        None => body.to_string(),
    }
}

/// The next page's address from a reply's `Link` header (GitHub's paging:
/// `<https://…&page=2>; rel="next", <https://…>; rel="last"`), when it is
/// HTTPS; None without one.
pub fn next_page_url(link: &str) -> Option<String> {
    link.split(',').find_map(|part| {
        let part = part.trim();
        let rest = part.strip_prefix('<')?;
        let (url, params) = rest.split_once('>')?;
        let next = params.split(';').any(|param| {
            let Some((name, value)) = param.trim().split_once('=') else {
                return false;
            };
            name.trim().eq_ignore_ascii_case("rel")
                && value
                    .trim()
                    .trim_matches('"')
                    .split_ascii_whitespace()
                    .any(|rel| rel.eq_ignore_ascii_case("next"))
        });
        (next && https(url.trim())).then(|| url.trim().to_string())
    })
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
