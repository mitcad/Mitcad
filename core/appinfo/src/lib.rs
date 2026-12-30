// SPDX-License-Identifier: MIT
//! Which MitCad is running (mitcad#5973): its version, and what a trial
//! package says of itself.
//!
//! A trial package is an ordinary build with one file more,
//! [`IDENTITY_FILE`] beside the program. The program reads it once at its
//! start ([`parse`], then [`set_trial`]); from then on [`version`] is the
//! file's version and [`stored_name`] a name of the trial's own, in every
//! crate that writes the version into a file or a request, or that keeps
//! files in the user's folders. Without the file both are the build's own.
//!
//! Every field is checked strictly and a file that fails is refused as a
//! whole: there is no half trial. The service is a name, never an address,
//! so that a file cannot send a sign-in elsewhere.

use std::fmt;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// The unfinished features only `--experimental` shows (mitcad#7998).
pub mod unfinished;

#[cfg(test)]
mod tests;

/// The identity file's name, in the folder of the program.
pub const IDENTITY_FILE: &str = "mitcad-trial.json";
/// The format this version reads.
pub const IDENTITY_FORMAT: u32 = 1;
/// A larger file is no identity.
pub const MAX_IDENTITY_SIZE: usize = 16 * 1024;

/// A build that is meant to become a release, or one nobody has tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrialKind {
    Prerelease,
    Untested,
}

impl TrialKind {
    pub fn name(self) -> &'static str {
        match self {
            TrialKind::Prerelease => "prerelease",
            TrialKind::Untested => "untested",
        }
    }
}

/// The MitCad Cloud a trial belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialService {
    Production,
    Staging,
    /// A stand-in on this computer, for the UI tests: only read by a build
    /// with the update test hooks (`docs/updates.md`).
    Loopback(u16),
}

impl TrialService {
    /// The service's address, built in.
    pub fn address(self) -> String {
        match self {
            TrialService::Production => "https://cloud.mitcad.org".to_owned(),
            TrialService::Staging => "https://cloud-staging.mitcad.org".to_owned(),
            TrialService::Loopback(port) => format!("http://127.0.0.1:{port}"),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TrialService::Production => "production",
            TrialService::Staging => "staging",
            TrialService::Loopback(_) => "loopback",
        }
    }
}

/// What a trial package says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialIdentity {
    pub channel: String,
    pub version: String,
    pub kind: TrialKind,
    pub commit: String,
    pub branch: String,
    pub service: TrialService,
}

impl TrialIdentity {
    /// The name the trial's preferences, data folder, keychain entries and
    /// installation carry, one for each channel.
    pub fn stored_name(&self) -> String {
        format!("MitCad Trial {}", self.channel)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentityFile {
    format: u32,
    channel: String,
    version: String,
    kind: TrialKind,
    commit: String,
    branch: String,
    service: String,
}

/// Why an identity file was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    TooLarge,
    /// Not JSON, a field missing, unknown or of another type.
    Unreadable(String),
    Format(u32),
    Channel,
    Version,
    Commit,
    Branch,
    Service,
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdentityError::TooLarge => write!(f, "the file is too large"),
            IdentityError::Unreadable(why) => write!(f, "it cannot be read: {why}"),
            IdentityError::Format(format) => write!(f, "format {format} is not known"),
            IdentityError::Channel => write!(f, "the channel's name is not valid"),
            IdentityError::Version => write!(f, "the version is not one of this channel"),
            IdentityError::Commit => write!(f, "the commit is not valid"),
            IdentityError::Branch => write!(f, "the branch's name is not valid"),
            IdentityError::Service => write!(f, "the service is not known"),
        }
    }
}

impl std::error::Error for IdentityError {}

/// A channel's name as MitCad Cloud takes it: a lower-case letter, then at
/// most 39 lower-case letters, digits and hyphens.
pub fn valid_channel(name: &str) -> bool {
    let bytes = name.as_bytes();
    matches!(bytes.first(), Some(b'a'..=b'z'))
        && bytes.len() <= 40
        && bytes
            .iter()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// A number of a version: digits without a leading zero.
fn valid_number(text: &str, longest: usize) -> bool {
    !text.is_empty()
        && text.len() <= longest
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text.len() == 1 || !text.starts_with('0'))
}

/// A trial version of the channel: the release it goes towards, then
/// `-<channel>.<YYYYMMDD>.<number of the day>` (`0.95.0-simulation.20261221.1`),
/// which semantic versioning orders by day and number, after the earlier
/// releases and before that release.
pub fn valid_trial_version(version: &str, channel: &str) -> bool {
    let Some((release, pre)) = version.split_once('-') else {
        return false;
    };
    let numbers: Vec<&str> = release.split('.').collect();
    if numbers.len() != 3 || !numbers.iter().all(|n| valid_number(n, 6)) {
        return false;
    }
    let Some(rest) = pre
        .strip_prefix(channel)
        .and_then(|rest| rest.strip_prefix('.'))
    else {
        return false;
    };
    let Some((day, number)) = rest.split_once('.') else {
        return false;
    };
    valid_number(day, 8) && valid_day(day) && valid_number(number, 6)
}

/// `YYYYMMDD` with a month and a day that exist.
fn valid_day(day: &str) -> bool {
    if day.len() != 8 {
        return false;
    }
    let part = |range: std::ops::Range<usize>| day[range].parse::<u32>().unwrap_or(0);
    let (year, month, date) = (part(0..4), part(4..6), part(6..8));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&date)
}

fn valid_commit(commit: &str) -> bool {
    (7..=64).contains(&commit.len())
        && commit
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_branch(branch: &str) -> bool {
    (1..=100).contains(&branch.len())
        && branch
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'))
}

fn service(name: &str, test_service: bool) -> Option<TrialService> {
    match name {
        "production" => Some(TrialService::Production),
        "staging" => Some(TrialService::Staging),
        _ if test_service => {
            let port = name.strip_prefix("loopback:")?;
            if !valid_number(port, 5) {
                return None;
            }
            port.parse()
                .ok()
                .filter(|&port| port != 0)
                .map(TrialService::Loopback)
        }
        _ => None,
    }
}

/// Reads an identity file. `test_service`: also a stand-in service on this
/// computer (`"loopback:<port>"`), for a build with the update test hooks.
pub fn parse(data: &[u8], test_service: bool) -> Result<TrialIdentity, IdentityError> {
    if data.len() > MAX_IDENTITY_SIZE {
        return Err(IdentityError::TooLarge);
    }
    let file: IdentityFile =
        serde_json::from_slice(data).map_err(|e| IdentityError::Unreadable(e.to_string()))?;
    if file.format != IDENTITY_FORMAT {
        return Err(IdentityError::Format(file.format));
    }
    if !valid_channel(&file.channel) {
        return Err(IdentityError::Channel);
    }
    if !valid_trial_version(&file.version, &file.channel) {
        return Err(IdentityError::Version);
    }
    if !valid_commit(&file.commit) {
        return Err(IdentityError::Commit);
    }
    if !valid_branch(&file.branch) {
        return Err(IdentityError::Branch);
    }
    let service = service(&file.service, test_service).ok_or(IdentityError::Service)?;
    Ok(TrialIdentity {
        channel: file.channel,
        version: file.version,
        kind: file.kind,
        commit: file.commit,
        branch: file.branch,
        service,
    })
}

static TRIAL: OnceLock<TrialIdentity> = OnceLock::new();

/// Makes this process the trial `identity`: once, at the program's start,
/// before anything asks for the version. False when it already was one.
pub fn set_trial(identity: TrialIdentity) -> bool {
    TRIAL.set(identity).is_ok()
}

/// The trial this process is, or `None` for an ordinary MitCad.
pub fn trial() -> Option<&'static TrialIdentity> {
    #[cfg(feature = "testing")]
    if let Some(identity) = testing::current() {
        return Some(identity);
    }
    TRIAL.get()
}

/// A trial for a part of one test, on its thread: the process's own
/// identity is set once and for every test.
#[cfg(feature = "testing")]
pub mod testing {
    use std::cell::Cell;

    use super::{TrialIdentity, TrialKind, TrialService};

    std::thread_local! {
        static CURRENT: Cell<Option<&'static TrialIdentity>> = const { Cell::new(None) };
    }

    pub(super) fn current() -> Option<&'static TrialIdentity> {
        CURRENT.get()
    }

    /// Runs `work` as the trial of `channel` with `version`.
    pub fn as_trial<R>(channel: &str, version: &str, work: impl FnOnce() -> R) -> R {
        struct Back(Option<&'static TrialIdentity>);
        impl Drop for Back {
            fn drop(&mut self) {
                CURRENT.set(self.0);
            }
        }
        // Kept for the test process: the accessors hand out 'static.
        let identity: &'static TrialIdentity = Box::leak(Box::new(TrialIdentity {
            channel: channel.to_owned(),
            version: version.to_owned(),
            kind: TrialKind::Prerelease,
            commit: "0123456".to_owned(),
            branch: "dev".to_owned(),
            service: TrialService::Production,
        }));
        let _back = Back(CURRENT.replace(Some(identity)));
        work()
    }
}

/// The version MitCad writes into files and requests: the trial's, else
/// the build's.
pub fn version() -> &'static str {
    trial().map_or(env!("CARGO_PKG_VERSION"), |t| t.version.as_str())
}

/// `MitCad <version>`, as files and requests name the program.
pub fn program() -> String {
    format!("MitCad {}", version())
}

/// The name of this MitCad's folder among the user's data.
pub fn stored_name() -> String {
    trial().map_or_else(|| "Mitcad".to_owned(), TrialIdentity::stored_name)
}
