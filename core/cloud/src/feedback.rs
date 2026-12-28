// SPDX-License-Identifier: MIT
//! Feedback and bug reports through MitCad Cloud (mitcad#1961): Help ›
//! Send Feedback and the crash and internal-error offers of a signed-in
//! user go to the service with their attachments, each part with its own
//! visibility.
//!
//! - **Visibility** ([`Visibility`], [`Section`]): the report's text, its
//!   diagnostics, the screenshot, the logs, the design's zip and any added
//!   files are each public or private. Private means the reporter, MitCad's
//!   developers and, for a member of an organisation, its admins and
//!   support contacts. The text's visibility is the report's: a private
//!   text makes the whole report private. Preselected: text and (masked)
//!   diagnostics public, the rest private; the organisation's policy
//!   ([`Policy`], the service's `/feedback/policy`) can preselect private
//!   or force it.
//! - **The outbox** ([`queue`], [`send`], [`retry`]): a report is first
//!   written into a folder of the application's (`outbox`): its fields,
//!   copies of its attachments and how far its upload got. Sending creates
//!   the report at the service, uploads each attachment resumably (chunks
//!   at the offset the service has; a broken chunk is continued from what
//!   arrived), then submits it; only then does anyone see it. A report
//!   that cannot be sent now (offline, signed out) waits there and is sent
//!   later; one the service refuses is removed (also one of a kind the
//!   reporting limits close, `report_kind_closed`, mitcad-cloud#84: it is
//!   never retried). Whoever sends a report holds its [`Claim`]: a second
//!   window or a second MitCad passes it over, so it goes once
//!   (mitcad#6498).
//! - **Grouping**: a crash or internal error carries its duplicate key
//!   (`mitcad-<hash>`); the service joins reports with the same key into
//!   one issue as occurrences.
//! - **My reports** ([`Api::feedback_reports`]): the user's own reports with
//!   their issue's status and the replies.
//! - **An imported assembly's files** (`pack`, mitcad#7096): the files an
//!   import read, packed as one zip when the report is sent.
//! - **Files added to a sent report** (`add`, mitcad#7096).
//!
//! Limit: a report with its attachments takes up to
//! [`Policy::max_report_bytes`] (the service's default 512 MiB), not
//! counted in the user's storage; so does each addition to a sent report.

mod add;
mod pack;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use mitcad_model::file::write_atomically;
use mitcad_vcs::remote::Control;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Api, Service, feedback_policy_without_account};
use crate::turns::stop_when_cancelled;

/// The largest report with its attachments when the service does not say:
/// the service's own default, 512 MiB (mitcad#5149, mitcad#7096).
pub const MAX_REPORT_BYTES: u64 = 512 << 20;
/// The most attachments of a report when the service does not say.
pub const MAX_ATTACHMENTS: usize = 50;
/// One chunk of a resumable upload.
const CHUNK: usize = 4 << 20;
/// The outbox entry's own file.
const ENTRY_FILE: &str = "report.json";
const ENTRY_FORMAT: &str = "mitcad-cloud-feedback";
/// The file in the entry's folder that its sender holds locked.
const CLAIM_FILE: &str = "sending.lock";
/// Broken chunks continued in one send before the report waits.
const RETRIES: u32 = 3;

/// Who sees a part of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Everyone: the public feedback board.
    Public,
    /// The reporter, MitCad's developers and, for an organisation's
    /// member, its admins and support contacts.
    Private,
}

/// The parts of a report that have a visibility of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// The title and the description (and a crash's what-happened, stack
    /// and recent actions): the report's own visibility.
    Text,
    /// MitCad's version, the system and the graphics, masked.
    Diagnostics,
    Screenshot,
    /// The log lines, the debug log and the session logs.
    Logs,
    /// The design's zip.
    Design,
    /// Files the user added.
    Files,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::Text,
        Section::Diagnostics,
        Section::Screenshot,
        Section::Logs,
        Section::Design,
        Section::Files,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Section::Text => "text",
            Section::Diagnostics => "diagnostics",
            Section::Screenshot => "screenshot",
            Section::Logs => "logs",
            Section::Design => "design",
            Section::Files => "files",
        }
    }

    /// The preselection without an organisation's policy: the text and
    /// the masked diagnostics public, everything else private.
    pub fn default_visibility(self) -> Visibility {
        match self {
            Section::Text | Section::Diagnostics => Visibility::Public,
            _ => Visibility::Private,
        }
    }

    /// The attachment's section on the service (`screenshot`, `logs`,
    /// `design`, `file`).
    fn attachment_kind(self) -> &'static str {
        match self {
            Section::Files | Section::Text | Section::Diagnostics => "file",
            other => other.key(),
        }
    }
}

fn default_max() -> u64 {
    MAX_REPORT_BYTES
}

/// The policy from `/feedback/policy`: Community without a token,
/// or the caller's policy with a token. An organisation may force its
/// members' reports to be private.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    #[serde(default)]
    pub organisation_id: Option<String>,
    /// The organisation whose policy holds, None for a Community user.
    #[serde(default)]
    pub organisation_name: Option<String>,
    /// Every part private; public is refused.
    #[serde(default)]
    pub forced_private: bool,
    /// The preselection by section key; missing sections take
    /// [`Section::default_visibility`].
    #[serde(default)]
    pub defaults: BTreeMap<String, Visibility>,
    #[serde(default = "default_max")]
    pub max_report_bytes: u64,
    /// The most attachments a report takes.
    #[serde(default = "default_max_attachments")]
    pub max_attachments: usize,
    /// The service takes files added to a report already sent
    /// (mitcad-cloud#194); an older one does not say.
    #[serde(default)]
    pub issue_files: bool,
}

fn default_max_attachments() -> usize {
    MAX_ATTACHMENTS
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            organisation_id: None,
            organisation_name: None,
            forced_private: false,
            defaults: BTreeMap::new(),
            max_report_bytes: MAX_REPORT_BYTES,
            max_attachments: MAX_ATTACHMENTS,
            issue_files: false,
        }
    }
}

impl Policy {
    /// The preselected visibility of a section.
    pub fn visibility(&self, section: Section) -> Visibility {
        if self.forced_private || section == Section::Design {
            return Visibility::Private;
        }
        self.defaults
            .get(section.key())
            .copied()
            .unwrap_or_else(|| section.default_visibility())
    }

    /// A visibility the policy allows (private when it forces it).
    pub fn allowed(&self, wanted: Visibility) -> Visibility {
        if self.forced_private {
            Visibility::Private
        } else {
            wanted
        }
    }

    /// The policy with every section's preselection filled in, as the
    /// application reads it.
    pub fn effective(&self) -> Policy {
        let mut filled = self.clone();
        filled.defaults = Section::ALL
            .iter()
            .map(|section| (section.key().to_owned(), self.visibility(*section)))
            .collect();
        if filled.max_report_bytes == 0 {
            filled.max_report_bytes = MAX_REPORT_BYTES;
        }
        if filled.max_attachments == 0 {
            filled.max_attachments = MAX_ATTACHMENTS;
        }
        filled
    }

    /// The most bytes of one report's attachments.
    fn most_bytes(&self) -> u64 {
        if self.max_report_bytes == 0 {
            MAX_REPORT_BYTES
        } else {
            self.max_report_bytes
        }
    }

    /// The most attachments of one report.
    fn most_attachments(&self) -> usize {
        if self.max_attachments == 0 {
            MAX_ATTACHMENTS
        } else {
            self.max_attachments
        }
    }
}

/// A report as the application gives it: the masked text as previewed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewReport {
    /// `bug`, `wish`, `other` or `question` (mitcad-cloud#86); the service
    /// also takes `tweak` and `feature`.
    pub kind: String,
    pub title: String,
    /// The report's Markdown: the description and the other text sections.
    #[serde(default)]
    pub text: String,
    pub text_visibility: Visibility,
    /// The diagnostics' text ("" none).
    #[serde(default)]
    pub diagnostics: String,
    #[serde(default = "private")]
    pub diagnostics_visibility: Visibility,
    /// A crash's or an internal error's duplicate key (`mitcad-<hash>`).
    #[serde(default)]
    pub duplicate_key: Option<String>,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub platform: String,
    /// How MitCad's team may reach the reporter; only staff see it.
    #[serde(default)]
    pub contact: Option<String>,
    /// The organisation the report is for (a member of several).
    #[serde(default)]
    pub organisation_id: Option<String>,
}

fn private() -> Visibility {
    Visibility::Private
}

/// An attachment as the application gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GivenAttachment {
    /// The file on this computer.
    pub path: String,
    /// Its name in the report ("" the file's own).
    #[serde(default)]
    pub name: String,
    pub section: Section,
    pub visibility: Visibility,
    /// The application made the file for this report (a screenshot, the
    /// design's zip): moved into the outbox, not copied.
    #[serde(default)]
    pub owned: bool,
}

/// An attachment in the outbox and how far its upload got.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct EntryAttachment {
    /// Its copy in the entry's folder.
    file: String,
    name: String,
    section: Section,
    visibility: Visibility,
    size: u64,
    sha256: String,
    #[serde(default)]
    media_type: String,
    #[serde(default)]
    upload_id: Option<String>,
    #[serde(default)]
    offset: u64,
    #[serde(default)]
    complete: bool,
}

/// A report in the outbox.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    format: String,
    /// The service it goes to.
    service: String,
    created: u64,
    report: NewReport,
    attachments: Vec<EntryAttachment>,
    /// The report at the service once created (not submitted yet).
    #[serde(default)]
    report_id: Option<String>,
    /// The issue the files are added to ([`add`]); None for a new report.
    #[serde(default)]
    issue_id: Option<String>,
}

/// A report at the service: one submission, with its issue (the item
/// that reports with the same fault are grouped into).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedbackReport {
    pub id: String,
    #[serde(default)]
    pub issue_id: Option<String>,
    /// The issue's number on the board.
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    /// The issue's status: new, needs_info, confirmed, planned,
    /// in_progress, fixed, wont_do, duplicate; answered closes a question
    /// (mitcad-cloud#86).
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub visibility: Option<Visibility>,
    /// The organisation a private report is private to.
    #[serde(default)]
    pub organisation_name: Option<String>,
    /// The issue's web page (absolute once read by the client).
    #[serde(default)]
    pub url: Option<String>,
    /// The version that fixed it, with the status `fixed`.
    #[serde(default)]
    pub fixed_in: Option<String>,
    /// The report joined an issue already known by its duplicate key.
    #[serde(default)]
    pub duplicate_of_known: bool,
    /// The issue's reports.
    #[serde(default)]
    pub occurrences: Option<u64>,
    #[serde(default)]
    pub attachments: Vec<ReportAttachment>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub replies_count: u64,
    #[serde(default)]
    pub last_reply: Option<Reply>,
    #[serde(default)]
    pub replies: Vec<Reply>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportAttachment {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub visibility: Option<Visibility>,
    /// `uploading` (send the bytes through `upload_id`) or `stored`.
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub upload_id: Option<String>,
}

/// A reply to a report: from MitCad's team (`staff`) or the reporter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub staff: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportPage {
    pub items: Vec<FeedbackReport>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// A resumable upload at the service: how much of it has arrived.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UploadState {
    pub id: String,
    #[serde(default)]
    pub size: u64,
    pub offset: u64,
}

/// An issue of the board (Similar reports).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IssueSummary {
    pub id: String,
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub occurrences: u64,
    #[serde(default)]
    pub organisation_name: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub votes: u64,
    #[serde(default)]
    pub visibility: Option<Visibility>,
    #[serde(default)]
    pub url: Option<String>,
    /// The signed-in caller may add a vote (mitcad-cloud#85); None when
    /// the service does not say (an older service: they may).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_vote: Option<bool>,
    /// Why not, with `can_vote` false: `karma` (the caller's karma is
    /// below the minimum to vote; never a number).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vote_blocked: Option<String>,
    /// While a public issue gathers votes before review: its kind's votes
    /// for review and how many more it needs ("Needs 7 more votes before
    /// review").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub votes_for_card: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub votes_needed: Option<u64>,
}

/// The reporter kinds of the service (mitcad-cloud#84, #86): bug, tweak,
/// feature and question.
pub const REPORT_KINDS: [&str; 4] = ["bug", "tweak", "feature", "question"];

/// One reporter kind and whether the caller may make a report of it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindOpen {
    pub kind: String,
    pub open: bool,
}

/// The caller's report kinds (the service's `GET /feedback/report-kinds`):
/// a kind the reporting limits close for the caller now is not open. Never
/// a karma number.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ReportKinds {
    #[serde(default)]
    pub kinds: Vec<KindOpen>,
}

impl ReportKinds {
    /// Whether the caller may make a report of `kind` now. The form's
    /// older kinds follow the service's (a wish follows feature, other
    /// follows bug, as the service sorts them); a kind the service does not
    /// list is open (it decides at Send).
    pub fn is_open(&self, kind: &str) -> bool {
        let limited = match kind {
            "wish" => "feature",
            "other" => "bug",
            other => other,
        };
        self.kinds
            .iter()
            .find(|k| k.kind == limited)
            .is_none_or(|k| k.open)
    }

    /// Every kind the app's form may show (the service's four and the
    /// form's older wish and other) with whether it is open, for the app.
    pub fn open_map(&self) -> BTreeMap<String, bool> {
        REPORT_KINDS
            .iter()
            .chain(["wish", "other"].iter())
            .map(|kind| ((*kind).to_owned(), self.is_open(kind)))
            .collect()
    }
}

/// The issue a crash's or an internal error's duplicate key belongs to,
/// when the user may see it (the service's `/feedback/known`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnownIssue {
    pub id: String,
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub fixed_in: Option<String>,
    #[serde(default)]
    pub visibility: Option<Visibility>,
    /// The reports of it so far.
    #[serde(default)]
    pub occurrences: u64,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IssuePage {
    pub items: Vec<IssueSummary>,
    #[serde(default)]
    pub next_cursor: Option<String>,
    /// The board's counts by tab: all, bug, tweak, feature, question
    /// (mitcad-cloud#86), wish, other and mine.
    #[serde(default)]
    pub counts: BTreeMap<String, u64>,
}

/// A size for people in decimal units ("200 MB", "850 kB").
pub fn size_text(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        let mb = bytes as f64 / 1e6;
        if mb >= 10.0 || (mb - mb.round()).abs() < 0.05 {
            format!("{} MB", mb.round())
        } else {
            format!("{mb:.1} MB")
        }
    } else if bytes >= 1000 {
        format!("{} kB", (bytes as f64 / 1e3).round())
    } else {
        format!("{bytes} bytes")
    }
}

/// An address the service gave relative to itself, made absolute.
pub(crate) fn absolute_url(service: &Service, url: Option<String>) -> Option<String> {
    url.map(|url| {
        if url.starts_with('/') {
            format!("{}{url}", service.address)
        } else {
            url
        }
    })
}

/// The attachments' bytes together, as the service counts them.
fn bytes_of(attachments: &[GivenAttachment]) -> Result<Vec<u64>> {
    attachments
        .iter()
        .map(|given| {
            fs::metadata(&given.path)
                .map(|data| data.len())
                .map_err(|e| CloudError::io("cannot read a file to attach", &e))
        })
        .collect()
}

/// Refuses more attachments, or more bytes of them, than the policy takes,
/// naming the largest: leaving it out helps most. `added`: files for a
/// report already sent, which have no design zip among them.
fn check_attachments(attachments: &[GivenAttachment], policy: &Policy, added: bool) -> Result<()> {
    let most = policy.most_attachments();
    if attachments.len() > most {
        return Err(CloudError::new(
            ErrorClass::TooLarge,
            format!("A report takes up to {most} attachments. Pick fewer files."),
        )
        .with_detail(json!({"code": "too_many_attachments", "limit": most})));
    }
    let limit = policy.most_bytes();
    let sizes = bytes_of(attachments)?;
    if sizes.iter().sum::<u64>() <= limit {
        return Ok(());
    }
    let largest = attachments
        .iter()
        .zip(&sizes)
        .max_by_key(|(_, size)| **size)
        .map_or_else(|| "the report".to_owned(), |(given, _)| display_name(given));
    let most = size_text(limit);
    let message = if added {
        format!("Could not attach {largest}: reports take up to {most}. Pick fewer files.")
    } else {
        format!(
            "Could not attach {largest}: reports take up to {most}. Leave out the design zip or pick fewer files."
        )
    };
    Err(CloudError::new(ErrorClass::TooLarge, message)
        .with_detail(json!({"code": "too_large", "limit": limit})))
}

/// The SHA-256 of a file, read in pieces.
fn file_sha256(path: &Path) -> Result<String> {
    let mut file =
        fs::File::open(path).map_err(|e| CloudError::io("cannot read a file to attach", &e))?;
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| CloudError::io("cannot read a file to attach", &e))?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
    }
    Ok(context
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// A name made safe as a file's name in the entry's folder.
fn safe_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if safe.is_empty() || safe.starts_with('.') {
        format!("file{safe}")
    } else {
        safe
    }
}

fn entry_dirs(outbox: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(outbox)
        .map(|read| {
            read.filter_map(std::result::Result::ok)
                .map(|e| e.path())
                .filter(|p| p.join(ENTRY_FILE).is_file())
                .collect()
        })
        .unwrap_or_default();
    // Oldest first (the names start with the time).
    dirs.sort();
    dirs
}

fn load(dir: &Path) -> Result<Entry> {
    let data = fs::read(dir.join(ENTRY_FILE))
        .map_err(|e| CloudError::io("cannot read a waiting report", &e))?;
    let entry: Entry = serde_json::from_slice(&data)
        .map_err(|_| CloudError::invalid("a waiting report is not readable"))?;
    if entry.format != ENTRY_FORMAT {
        return Err(CloudError::invalid("a waiting report is not readable"));
    }
    Ok(entry)
}

fn store(dir: &Path, entry: &Entry) -> Result<()> {
    let text = serde_json::to_vec_pretty(entry).map_err(|e| CloudError::invalid(e.to_string()))?;
    write_atomically(&dir.join(ENTRY_FILE), &text)
        .map_err(|e| CloudError::io("cannot write a waiting report", &e))
}

/// The right to send one outbox entry (mitcad#6498): its lock file held
/// locked, by one thread of one MitCad at a time. The system gives it back
/// when the process ends, however it ends.
#[derive(Debug)]
pub struct Claim {
    /// None: a file system without locks, where the entry is sent as if
    /// nobody else could.
    _file: Option<fs::File>,
}

impl Claim {
    /// The claim of the entry in `dir`; None while another has it, and when
    /// the entry is gone (sent meanwhile).
    fn take(dir: &Path) -> Option<Self> {
        if !dir.join(ENTRY_FILE).is_file() {
            return None;
        }
        let claim = Self::lock(dir)?;
        dir.join(ENTRY_FILE).is_file().then_some(claim)
    }

    fn lock(dir: &Path) -> Option<Self> {
        let Ok(file) = fs::File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(dir.join(CLAIM_FILE))
        else {
            return Some(Self { _file: None });
        };
        match file.try_lock() {
            Ok(()) => Some(Self { _file: Some(file) }),
            Err(fs::TryLockError::WouldBlock) => None,
            Err(fs::TryLockError::Error(_)) => Some(Self { _file: None }),
        }
    }
}

/// Removes the entry in `dir`, sent or refused: first what makes it one,
/// so that nobody claims it once the claim is given back, then its folder
/// (Windows keeps a folder whose file is open).
fn remove_entry(dir: &Path, claim: &mut Option<Claim>) {
    let _ = fs::remove_file(dir.join(ENTRY_FILE));
    *claim = None;
    let _ = fs::remove_dir_all(dir);
}

/// A new folder of the outbox for a report made at `stamp`, this caller's
/// alone.
fn new_entry_dir(outbox: &Path, stamp: u64) -> Result<PathBuf> {
    for n in 0..1000 {
        let dir = outbox.join(format!("{stamp:012}-{n:03}"));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(CloudError::io("cannot make the reports' folder", &e)),
        }
    }
    Err(CloudError::invalid("too many waiting reports"))
}

/// Writes a report into the outbox: its fields and its attachments'
/// copies (moved when the application made them for the report). Refused
/// when it is larger than the policy's limit, before anything is copied.
/// The entry's folder comes with its claim, taken before anybody can see
/// the entry.
pub fn queue(
    outbox: &Path,
    service: &Service,
    report: NewReport,
    attachments: &[GivenAttachment],
    policy: &Policy,
) -> Result<(PathBuf, Claim)> {
    if report.title.trim().is_empty() {
        return Err(CloudError::invalid("the report needs a title"));
    }
    check_attachments(attachments, policy, false)?;
    let mut report = report;
    // Visibilities the policy forbids are never sent.
    report.text_visibility = policy.allowed(report.text_visibility);
    report.diagnostics_visibility = policy.allowed(report.diagnostics_visibility);

    fs::create_dir_all(outbox)
        .map_err(|e| CloudError::io("cannot make the reports' folder", &e))?;
    let stamp = crate::workcopy::now();
    let dir = new_entry_dir(outbox, stamp)?;
    fs::create_dir_all(dir.join("files"))
        .map_err(|e| CloudError::io("cannot make the reports' folder", &e))?;
    let claim = Claim::lock(&dir).unwrap_or(Claim { _file: None });
    let entries = match copy_attachments(&dir, attachments, policy) {
        Ok(entries) => entries,
        Err(error) => {
            // Nothing half-made stays in the outbox.
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
    };
    let entry = Entry {
        format: ENTRY_FORMAT.to_owned(),
        service: service.address.clone(),
        created: stamp,
        report,
        attachments: entries,
        report_id: None,
        issue_id: None,
    };
    if let Err(error) = store(&dir, &entry) {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok((dir, claim))
}

/// The attachments' copies in the entry's folder `dir` (moved when owned).
fn copy_attachments(
    dir: &Path,
    attachments: &[GivenAttachment],
    policy: &Policy,
) -> Result<Vec<EntryAttachment>> {
    let mut entries = Vec::new();
    for (index, given) in attachments.iter().enumerate() {
        let name = display_name(given);
        let file = format!("files/{index:02}-{}", safe_name(&name));
        let target = dir.join(&file);
        let moved = given.owned && fs::rename(&given.path, &target).is_ok();
        if !moved {
            fs::copy(&given.path, &target)
                .map_err(|e| CloudError::io("cannot copy a file to attach", &e))?;
        }
        let size = fs::metadata(&target)
            .map_err(|e| CloudError::io("cannot read a file to attach", &e))?
            .len();
        entries.push(EntryAttachment {
            file,
            media_type: media_type(&name).to_owned(),
            name,
            section: given.section,
            // The design's zip is always private (owner 18.11.2026).
            visibility: if given.section == Section::Design {
                Visibility::Private
            } else {
                policy.allowed(given.visibility)
            },
            size,
            sha256: file_sha256(&target)?,
            upload_id: None,
            offset: 0,
            complete: false,
        });
    }
    Ok(entries)
}

/// An attachment's media type by its name's extension.
fn media_type(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "zip" => "application/zip",
        "txt" | "log" | "md" => "text/plain",
        "json" | "mitcad" => "application/json",
        _ => "application/octet-stream",
    }
}

fn display_name(given: &GivenAttachment) -> String {
    if given.name.trim().is_empty() {
        Path::new(&given.path)
            .file_name()
            .map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned())
    } else {
        given.name.trim().to_owned()
    }
}

/// The attachments as a request to the service lists them.
fn attachments_json(entry: &Entry) -> Vec<Value> {
    entry
        .attachments
        .iter()
        .map(|a| {
            json!({"name": a.name, "section": a.section.attachment_kind(), "size": a.size,
                   "sha256": a.sha256, "media_type": a.media_type, "visibility": a.visibility})
        })
        .collect()
}

/// The report's request to the service.
fn request(entry: &Entry) -> Value {
    let report = &entry.report;
    let attachments = attachments_json(entry);
    let mut body = json!({
        "kind": report.kind,
        "title": report.title,
        "text": report.text,
        "text_visibility": report.text_visibility,
        "diagnostics": report.diagnostics,
        "diagnostics_visibility": report.diagnostics_visibility,
        "version": report.version,
        "platform": report.platform,
        "attachments": attachments,
    });
    if let Some(key) = report.duplicate_key.as_deref().filter(|k| !k.is_empty()) {
        // The service's form: `mitcad-<hash>`.
        let key = if key.starts_with("mitcad-") {
            key.to_owned()
        } else {
            format!("mitcad-{key}")
        };
        body["duplicate_key"] = json!(key.to_ascii_lowercase());
    }
    if let Some(contact) = report.contact.as_deref().filter(|c| !c.trim().is_empty()) {
        body["contact"] = json!(contact.trim());
    }
    if let Some(organisation) = report.organisation_id.as_deref().filter(|o| !o.is_empty()) {
        body["organisation_id"] = json!(organisation);
    }
    body
}

/// Whether a failure leaves the report waiting in the outbox (sent
/// later) rather than removed.
fn keeps_waiting(error: &CloudError) -> bool {
    error.is_transient() || matches!(error.class, ErrorClass::SignedOut | ErrorClass::SignInEnded)
}

/// What becomes of an entry whose sending is cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhenCancelled {
    /// The user cancelled the report: it goes.
    Removed,
    /// A report that waited: it waits on (mitcad#6498).
    Waits,
}

/// Sends the outbox entry at `dir`, whose `claim` the caller has: creates
/// the report (once), uploads what has not arrived, submits it and removes
/// the entry, the claim with it. A failure that can pass (offline, signed
/// out) leaves the entry waiting; any other removes it.
pub fn send(
    api: &Api,
    dir: &Path,
    claim: &mut Option<Claim>,
    cancelled: WhenCancelled,
    control: Option<&Control>,
) -> Result<FeedbackReport> {
    let mut entry = load(dir)?;
    let mut answer = send_entry(api, dir, &mut entry, control);
    // The service no longer knows the report or an upload (expired while
    // it waited): once more from the start.
    if let Err(error) = &answer
        && error.class == ErrorClass::NotFound
        && entry.report_id.is_some()
    {
        entry.report_id = None;
        for attachment in &mut entry.attachments {
            attachment.upload_id = None;
            attachment.offset = 0;
            attachment.complete = false;
        }
        store(dir, &entry)?;
        answer = send_entry(api, dir, &mut entry, control);
    }
    match answer {
        Ok(mut report) => {
            report.url = absolute_url(&api.service, report.url.take());
            remove_entry(dir, claim);
            Ok(report)
        }
        Err(error) if keeps_waiting(&error) => Err(error),
        Err(error) if error.class == ErrorClass::Cancelled && cancelled == WhenCancelled::Waits => {
            Err(error)
        }
        Err(error) => {
            remove_entry(dir, claim);
            Err(error)
        }
    }
}

fn send_entry(
    api: &Api,
    dir: &Path,
    entry: &mut Entry,
    control: Option<&Control>,
) -> Result<FeedbackReport> {
    let report_id = match &entry.report_id {
        Some(id) => id.clone(),
        None => {
            let created = match &entry.issue_id {
                Some(issue) => api.add_issue_files(issue, &add::request(entry))?,
                None => api.create_report(&request(entry))?,
            };
            // The service's attachments in the order sent, else by name.
            for (index, attachment) in entry.attachments.iter_mut().enumerate() {
                let theirs = created
                    .attachments
                    .get(index)
                    .filter(|a| a.name == attachment.name)
                    .or_else(|| {
                        created
                            .attachments
                            .iter()
                            .find(|a| a.name == attachment.name)
                    });
                attachment.upload_id = theirs.and_then(|a| a.upload_id.clone());
                attachment.offset = 0;
                // The service has these bytes already.
                attachment.complete = theirs.is_some_and(|a| a.state == "stored");
                if attachment.upload_id.is_none() && !attachment.complete {
                    return Err(CloudError::new(
                        ErrorClass::Other,
                        "MitCad Cloud did not take an attachment",
                    )
                    .with_detail(json!({"code": "no_upload", "name": attachment.name})));
                }
            }
            entry.report_id = Some(created.id.clone());
            store(dir, entry)?;
            created.id
        }
    };
    let total: u64 = entry.attachments.iter().map(|a| a.size).sum::<u64>().max(1);
    for index in 0..entry.attachments.len() {
        if entry.attachments[index].complete {
            continue;
        }
        upload_attachment(api, dir, entry, index, total, control)?;
    }
    if let Some(control) = control {
        control.report("Sending the report", Some(100));
    }
    api.submit_report(&report_id)
}

/// The bytes of all attachments sent so far.
fn sent(entry: &Entry) -> u64 {
    entry
        .attachments
        .iter()
        .map(|a| if a.complete { a.size } else { a.offset })
        .sum()
}

fn upload_attachment(
    api: &Api,
    dir: &Path,
    entry: &mut Entry,
    index: usize,
    total: u64,
    control: Option<&Control>,
) -> Result<()> {
    let attachment = entry.attachments[index].clone();
    let upload = attachment
        .upload_id
        .clone()
        .ok_or_else(|| CloudError::invalid("an attachment has no upload"))?;
    let mut offset = attachment.offset;
    if offset > 0 {
        // Waited: continue from what the service has.
        offset = api.upload_state(&upload)?.offset;
    }
    let mut file = fs::File::open(dir.join(&attachment.file))
        .map_err(|e| CloudError::io("cannot read a file to attach", &e))?;
    let mut failures = 0;
    let mut buffer = vec![0u8; CHUNK];
    while offset < attachment.size {
        if control.is_some_and(Control::is_cancelled) {
            return Err(CloudError::new(ErrorClass::Cancelled, "cancelled"));
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| CloudError::io("cannot read a file to attach", &e))?;
        let want = usize::try_from((attachment.size - offset).min(CHUNK as u64)).unwrap_or(CHUNK);
        file.read_exact(&mut buffer[..want])
            .map_err(|e| CloudError::io("cannot read a file to attach", &e))?;
        match api.append_upload(&upload, offset, &buffer[..want]) {
            Ok(state) if state.offset > offset => {
                offset = state.offset.min(attachment.size);
                failures = 0;
            }
            // The service took nothing: asked again, a few times.
            Ok(_) if failures < RETRIES => failures += 1,
            Ok(_) => {
                return Err(CloudError::new(
                    ErrorClass::Network,
                    "MitCad Cloud did not take the file",
                ));
            }
            // A chunk broke off, or the offsets disagree: continue from
            // what arrived.
            Err(error) if (error.is_transient() || is_conflict(&error)) && failures < RETRIES => {
                failures += 1;
                std::thread::sleep(Duration::from_millis(200 * u64::from(failures)));
                offset = api.upload_state(&upload)?.offset;
            }
            Err(error) => {
                entry.attachments[index].offset = offset;
                let _ = store(dir, entry);
                return Err(error);
            }
        }
        entry.attachments[index].offset = offset;
        store(dir, entry)?;
        if let Some(control) = control {
            let percent = (sent(entry) * 99 / total).min(99) as u8;
            control.report(&format!("Sending {}", attachment.name), Some(percent));
        }
    }
    api.complete_upload(&upload)?;
    entry.attachments[index].offset = attachment.size;
    entry.attachments[index].complete = true;
    store(dir, entry)
}

fn is_conflict(error: &CloudError) -> bool {
    error
        .detail
        .as_ref()
        .and_then(|d| d.get("status"))
        .and_then(Value::as_u64)
        == Some(409)
}

/// The reports waiting in the outbox: (folder, title, service), oldest
/// first.
pub fn waiting(outbox: &Path) -> Vec<(PathBuf, String, String)> {
    entry_dirs(outbox)
        .into_iter()
        .filter_map(|dir| {
            let entry = load(&dir).ok()?;
            Some((dir, entry.report.title, entry.service))
        })
        .collect()
}

/// What [`retry`] did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Retried {
    pub sent: Vec<FeedbackReport>,
    /// Still waiting (for this service or another), those being sent
    /// included.
    pub waiting: usize,
    /// Passed over: another window or another MitCad sends them now
    /// (mitcad#6498).
    pub sending: usize,
    /// Refused by the service and removed (their titles).
    pub refused: Vec<String>,
}

/// Sends the reports waiting for `service`, oldest first; stops at the
/// first that has to wait again. One that is being sent already is passed
/// over.
pub fn retry(api: &Api, outbox: &Path, control: Option<&Control>) -> Result<Retried> {
    let mut retried = Retried {
        sent: Vec::new(),
        waiting: 0,
        sending: 0,
        refused: Vec::new(),
    };
    let mut stopped: Option<CloudError> = None;
    for (dir, title, service) in waiting(outbox) {
        if service != api.service.address || stopped.is_some() {
            continue;
        }
        if let Err(error) = stop_when_cancelled(control) {
            stopped = Some(error);
            continue;
        }
        let mut claim = Claim::take(&dir);
        if claim.is_none() {
            // Being sent, or sent since the list was read.
            retried.sending += usize::from(dir.join(ENTRY_FILE).is_file());
            continue;
        }
        match send(api, &dir, &mut claim, WhenCancelled::Waits, control) {
            Ok(report) => retried.sent.push(report),
            Err(error) if keeps_waiting(&error) || error.class == ErrorClass::Cancelled => {
                stopped = Some(error);
            }
            Err(_) => retried.refused.push(title),
        }
    }
    retried.waiting = waiting(outbox).len();
    match stopped {
        // Nothing went: the reason is the answer's failure.
        Some(error) if retried.sent.is_empty() && retried.refused.is_empty() => Err(error),
        _ => Ok(retried),
    }
}

/// A command's `attachments`.
fn attachments_of(command: &Value) -> Result<Vec<GivenAttachment>> {
    serde_json::from_value(command.get("attachments").cloned().unwrap_or(json!([])))
        .map_err(|e| CloudError::invalid(format!("not an attachment: {e}")))
}

/// A command's `policy`, the service's defaults without one.
fn policy_of(command: &Value) -> Policy {
    command
        .get("policy")
        .cloned()
        .and_then(|p| serde_json::from_value(p).ok())
        .unwrap_or_default()
}

/// The JSON commands of feedback (`feedback_*`, reference/documents.md "MitCad Cloud:
/// feedback").
pub(crate) fn command(name: &str, command: &Value, control: Option<&Control>) -> Result<Value> {
    use crate::session;
    let text = |field: &str| -> Result<String> {
        command
            .get(field)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| CloudError::invalid(format!("the command needs \"{field}\"")))
    };
    let service = || Service::parse(&text("service")?);
    let outbox = || text("outbox").map(PathBuf::from);
    match name {
        "feedback_policy" => {
            let service = service()?;
            let result = if command["without_account"].as_bool() == Some(true) {
                feedback_policy_without_account(&service)
            } else {
                session::with_api(&service, Api::feedback_policy)
            };
            let policy = match result {
                Ok(policy) => policy,
                // A service without a policy of its own: the preselection
                // of a Community user.
                Err(error) if error.class == ErrorClass::NotFound => Policy::default(),
                Err(error) => return Err(error),
            };
            Ok(json!({"policy": policy.effective()}))
        }
        "feedback_report_kinds" => {
            let service = service()?;
            let kinds = session::with_api(&service, Api::feedback_report_kinds)?;
            Ok(json!({"kinds": kinds.kinds, "open": kinds.open_map()}))
        }
        "feedback_send" => {
            let service = service()?;
            let outbox = outbox()?;
            let report: NewReport = serde_json::from_value(command["report"].clone())
                .map_err(|e| CloudError::invalid(format!("not a report: {e}")))?;
            let mut attachments = attachments_of(command)?;
            let policy = policy_of(command);
            // An imported assembly's files (mitcad#7096): packed now, unless
            // the rest alone is over the limit, which queue() then says.
            let mut packed = Value::Null;
            let mut zip = None;
            if let Some(files) = command.get("imported_files").filter(|f| !f.is_null()) {
                let files: pack::ImportedFiles = serde_json::from_value(files.clone())
                    .map_err(|e| CloudError::invalid(format!("not the imported files: {e}")))?;
                let limit = policy.most_bytes();
                let others: u64 = bytes_of(&attachments)?.iter().sum();
                if let Some(room) = limit.checked_sub(others) {
                    let made = pack::pack(&files, room, limit, pack::home().as_deref(), control)?;
                    packed = json!({"files": made.files, "left_out": made.left_out,
                                    "size": made.size});
                    attachments.push(GivenAttachment {
                        path: files.zip.clone(),
                        name: files.name,
                        section: Section::Design,
                        visibility: Visibility::Private,
                        owned: true,
                    });
                    zip = Some(files.zip);
                }
            }
            let queued = queue(&outbox, &service, report, &attachments, &policy);
            if let Some(zip) = zip {
                // Moved into the outbox, or copied there, or not needed.
                let _ = fs::remove_file(zip);
            }
            let (dir, claim) = queued?;
            let mut claim = Some(claim);
            let report = session::with_api(&service, |api| {
                send(api, &dir, &mut claim, WhenCancelled::Removed, control)
            })?;
            Ok(json!({"report": report, "waiting": waiting(&outbox).len(), "packed": packed}))
        }
        "feedback_add_files" => {
            let service = service()?;
            let folder = text("folder").map(PathBuf::from)?;
            let issue = text("issue_id")?;
            let words = command.get("text").and_then(Value::as_str).unwrap_or("");
            let attachments = attachments_of(command)?;
            let policy = policy_of(command);
            let (dir, claim) =
                add::prepare(&folder, &service, &issue, words, &attachments, &policy)?;
            let mut claim = Some(claim);
            let report = session::with_api(&service, |api| {
                send(api, &dir, &mut claim, WhenCancelled::Waits, control)
            })?;
            Ok(json!({"report": report}))
        }
        "feedback_retry" => {
            let service = service()?;
            let outbox = outbox()?;
            let retried = session::with_api(&service, |api| retry(api, &outbox, control))?;
            Ok(json!(retried))
        }
        "feedback_waiting" => {
            let titles: Vec<String> = waiting(&outbox()?)
                .into_iter()
                .map(|(_, title, _)| title)
                .collect();
            Ok(json!({"waiting": titles.len(), "titles": titles}))
        }
        "feedback_reports" => {
            let service = service()?;
            let mut items = session::with_api(&service, Api::feedback_reports)?;
            for item in &mut items {
                item.url = absolute_url(&service, item.url.take());
            }
            Ok(json!({"items": items}))
        }
        "feedback_report" => {
            let service = service()?;
            let id = text("id")?;
            let mut report = session::with_api(&service, |api| api.feedback_report(&id))?;
            report.url = absolute_url(&service, report.url.take());
            Ok(json!({"report": report}))
        }
        "feedback_similar" => {
            let service = service()?;
            let query = text("q")?;
            let mut items = session::with_api(&service, |api| api.similar_issues(&query))?;
            for item in &mut items {
                item.url = absolute_url(&service, item.url.take());
            }
            Ok(json!({"items": items}))
        }
        "feedback_known" => {
            let service = service()?;
            let key = text("key")?;
            let key = if key.starts_with("mitcad-") {
                key
            } else {
                format!("mitcad-{key}")
            };
            let mut known = session::with_api(&service, |api| api.known_issue(&key))?;
            if let Some(issue) = &mut known {
                issue.url = absolute_url(&service, issue.url.take());
            }
            Ok(json!({"known": known}))
        }
        "feedback_answer" => {
            let service = service()?;
            let issue = text("issue_id")?;
            let answer = text("text")?;
            if answer.trim().is_empty() || answer.chars().count() > 10_000 {
                return Err(CloudError::invalid(
                    "the answer needs a text of at most 10000 characters",
                ));
            }
            session::with_api(&service, |api| api.comment_issue(&issue, answer.trim()))?;
            Ok(json!({"answered": true}))
        }
        "feedback_me_too" => {
            let service = service()?;
            let issue = text("issue_id")?;
            let mut body = json!({});
            for field in ["diagnostics", "version", "platform"] {
                if let Some(value) = command.get(field).and_then(Value::as_str) {
                    body[field] = json!(value);
                }
            }
            session::with_api(&service, |api| api.me_too(&issue, &body))?;
            Ok(json!({"me_too": true}))
        }
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn community_defaults() {
        let policy = Policy::default().effective();
        assert_eq!(policy.visibility(Section::Text), Visibility::Public);
        assert_eq!(policy.visibility(Section::Diagnostics), Visibility::Public);
        for section in [
            Section::Screenshot,
            Section::Logs,
            Section::Design,
            Section::Files,
        ] {
            assert_eq!(
                policy.visibility(section),
                Visibility::Private,
                "{section:?}"
            );
        }
        assert_eq!(policy.defaults.len(), Section::ALL.len());
        assert_eq!(policy.max_report_bytes, MAX_REPORT_BYTES);
    }

    #[test]
    fn organisation_defaults_and_forced_private() {
        let mut policy = Policy {
            organisation_name: Some("Example Machines".to_owned()),
            ..Policy::default()
        };
        policy
            .defaults
            .insert("text".to_owned(), Visibility::Private);
        policy
            .defaults
            .insert("diagnostics".to_owned(), Visibility::Private);
        assert_eq!(policy.visibility(Section::Text), Visibility::Private);
        assert_eq!(policy.allowed(Visibility::Public), Visibility::Public);
        policy.forced_private = true;
        for section in Section::ALL {
            assert_eq!(policy.visibility(section), Visibility::Private);
        }
        assert_eq!(policy.allowed(Visibility::Public), Visibility::Private);
    }

    #[test]
    fn the_design_is_always_private() {
        let mut policy = Policy::default();
        policy
            .defaults
            .insert("design".to_owned(), Visibility::Public);
        assert_eq!(policy.visibility(Section::Design), Visibility::Private);
        assert_eq!(policy.effective().defaults["design"], Visibility::Private);
    }

    #[test]
    fn the_default_limit_is_the_services_own() {
        // MitCad Cloud's `feedback.max_report_bytes` defaults to 512 MiB
        // (mitcad-cloud#194); a policy without the field, or one never read
        // (without an account), takes the same (mitcad#5149).
        assert_eq!(MAX_REPORT_BYTES, 536_870_912);
        let empty: Policy = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty.max_report_bytes, 536_870_912);
        assert!(!empty.issue_files, "an older service takes no added files");
        let zero = Policy {
            max_report_bytes: 0,
            ..Policy::default()
        };
        assert_eq!(zero.effective().max_report_bytes, 536_870_912);
    }

    #[test]
    fn sizes_in_words() {
        assert_eq!(size_text(200_000_000), "200 MB");
        assert_eq!(size_text(2_100_000), "2.1 MB");
        assert_eq!(size_text(850_000), "850 kB");
        assert_eq!(size_text(12), "12 bytes");
    }

    #[test]
    fn report_kinds_follow_the_service() {
        let kinds: ReportKinds = serde_json::from_value(json!({"kinds": [
            {"kind": "bug", "open": true}, {"kind": "tweak", "open": true},
            {"kind": "feature", "open": false}, {"kind": "question", "open": true}]}))
        .unwrap();
        assert!(kinds.is_open("bug"));
        assert!(kinds.is_open("question"));
        assert!(!kinds.is_open("feature"));
        // The form's older kinds: a wish follows feature, other follows bug.
        assert!(!kinds.is_open("wish"));
        assert!(kinds.is_open("other"));
        // A kind the service does not list is left to Send.
        assert!(kinds.is_open("praise"));
        let open = kinds.open_map();
        assert_eq!(open.len(), 6);
        assert!(!open["feature"]);
        assert!(!open["wish"]);
        assert!(open["question"]);
        // A service without the reporting limits: everything open.
        assert!(ReportKinds::default().open_map().values().all(|open| *open));
    }

    #[test]
    fn refusals_in_the_services_words() {
        use crate::http::refusal_words;
        let said = "Could not send the report: a feature request needs more karma from \
                    your earlier reports than you have now.";
        assert_eq!(
            refusal_words("report_kind_closed", &json!({"message": said})).as_deref(),
            Some(said)
        );
        // Without a usable sentence: the client's own words.
        let own = refusal_words("vote_karma", &json!({"message": "x".repeat(400)})).unwrap();
        assert!(own.starts_with("Could not vote:"), "{own}");
        assert!(
            refusal_words("report_kind_closed", &json!({}))
                .unwrap()
                .starts_with("Could not send the report:")
        );
        // Any other refusal keeps the client's words by its class.
        assert_eq!(
            refusal_words("bad_request", &json!({"message": "No."})),
            None
        );
    }

    #[test]
    fn issue_votes_and_counts_read() {
        let page: IssuePage = serde_json::from_value(json!({
            "items": [{"id": "i1", "title": "Thread sizes", "votes": 3, "can_vote": false,
                       "vote_blocked": "karma", "votes_for_card": 10, "votes_needed": 7}],
            "counts": {"all": 2, "bug": 1, "question": 1}}))
        .unwrap();
        let issue = &page.items[0];
        assert_eq!(issue.can_vote, Some(false));
        assert_eq!(issue.vote_blocked.as_deref(), Some("karma"));
        assert_eq!(issue.votes_needed, Some(7));
        assert_eq!(page.counts["question"], 1);
        // An older service's issue: nothing said, nothing written back.
        let old: IssueSummary = serde_json::from_value(json!({"id": "i2"})).unwrap();
        assert_eq!(old.can_vote, None);
        let written = serde_json::to_value(&old).unwrap();
        assert!(written.get("can_vote").is_none());
    }

    #[test]
    fn safe_names() {
        assert_eq!(safe_name("Gearbox housing.zip"), "Gearbox_housing.zip");
        assert_eq!(safe_name(".hidden"), "file.hidden");
        assert_eq!(safe_name("a/b\\c"), "a_b_c");
    }
}
