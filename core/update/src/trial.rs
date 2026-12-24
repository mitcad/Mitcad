// SPDX-License-Identifier: MIT
//! The manifests of trial packages (mitcad#5973, `docs/updates.md` "Trial
//! versions"): what a MitCad Cloud channel offers a running trial.
//!
//! ```json
//! {
//! "manifest": {
//!   "format": 1,
//!   "channel": "simulation",
//!   "version": "0.95.0-simulation.20261221.1",
//!   "kind": "prerelease",
//!   "date": "2026-12-21",
//!   "expires": "2027-01-20",
//!   "base": "0.94.0",
//!   "assets": {
//!     "linux-x64": {
//!       "name": "mitcad-trial-simulation-20261221.1-linux-x64.AppImage",
//!       "size": 123456789,
//!       "sha256": "<64 hex digits>",
//!       "signature": "<128 hex digits>"
//!     }
//!   }
//! },
//! "signature": "<128 hex digits>"
//! }
//! ```
//!
//! The envelope and the keys are the release manifest's, but nothing of a
//! trial passes for a release or the other way round: the key is another
//! one (`packaging/trial-key.txt`), the manifest is signed after
//! [`TRIAL_MANIFEST_CONTEXT`], and a file's statement
//! ([`trial_file_statement`]) names the channel. There is no address in it:
//! the service gives a link to the file for the signed-in member. `base` is
//! the release the trial was made from; it tells when a release has come
//! out that is newer than the trial.

use mitcad_appinfo::{TrialKind, valid_channel, valid_trial_version};

use super::*;

/// The trial manifest format this version reads and writes.
pub const TRIAL_MANIFEST_FORMAT: u32 = 1;
/// What a trial manifest's signature signs before its bytes: never a
/// release manifest's.
pub const TRIAL_MANIFEST_CONTEXT: &[u8] = b"mitcad-trial-manifest\n";
/// The first line of a trial file's statement.
const TRIAL_FILE_CONTEXT: &str = "mitcad-trial-file";
/// How long the release tool signs a trial manifest for.
pub const TRIAL_VALIDITY_DAYS: i64 = 30;

/// A trial's file for one platform.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialAsset {
    /// The file's name, no path.
    pub name: String,
    pub size: u64,
    pub sha256: String,
    /// Of the [`trial_file_statement`].
    pub signature: String,
}

/// What one trial build of a channel is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialManifest {
    pub format: u32,
    pub channel: String,
    pub version: String,
    pub kind: TrialKind,
    /// The day it was made, `YYYY-MM-DD`.
    pub date: String,
    /// The last day the manifest is good for, `YYYY-MM-DD`.
    pub expires: String,
    /// The release the trial was made from.
    pub base: String,
    pub assets: BTreeMap<String, TrialAsset>,
}

/// What a trial file's signature signs: the channel, the version, the
/// platform, and the file's size and SHA-256.
pub fn trial_file_statement(
    channel: &str,
    version: &str,
    platform: &str,
    size: u64,
    sha256: &str,
) -> String {
    format!(
        "{TRIAL_FILE_CONTEXT}\nchannel {channel}\nversion {version}\nplatform {platform}\nsize {size}\nsha256 {sha256}\n"
    )
}

fn valid_platform(platform: &str) -> bool {
    !platform.is_empty()
        && platform
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn valid_file_name(name: &str) -> bool {
    (1..=200).contains(&name.len())
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
}

impl TrialManifest {
    /// Reads a trial manifest of `channel` and checks its signature with
    /// `keys` (the trial key) before anything else of it.
    pub fn read(data: &[u8], keys: &TrustedKeys, channel: &str) -> Result<TrialManifest> {
        if keys.is_empty() {
            return Err(UpdateError::NoTrialKey);
        }
        let envelope: Envelope<'_> = serde_json::from_slice(data)
            .map_err(|e| UpdateError::Manifest(format!("not a trial manifest ({e})")))?;
        let mut message = TRIAL_MANIFEST_CONTEXT.to_vec();
        message.extend_from_slice(envelope.manifest.get().as_bytes());
        if !keys.verifies(&message, &envelope.signature) {
            return Err(UpdateError::TrialSignature);
        }
        let manifest: TrialManifest = serde_json::from_str(envelope.manifest.get())
            .map_err(|e| UpdateError::Manifest(format!("the trial manifest is invalid ({e})")))?;
        manifest.validate()?;
        if manifest.channel != channel {
            return Err(UpdateError::Manifest(
                "the trial manifest is for another trial channel".into(),
            ));
        }
        Ok(manifest)
    }

    fn validate(&self) -> Result<()> {
        let invalid = |why: &str| Err(UpdateError::Manifest(format!("the trial manifest {why}")));
        if self.format != TRIAL_MANIFEST_FORMAT {
            return invalid("has a format this MitCad does not read");
        }
        if !valid_channel(&self.channel) {
            return invalid("has an invalid channel");
        }
        if !valid_trial_version(&self.version, &self.channel) {
            return invalid("has a version that is not one of its channel");
        }
        if !parse_version(&self.base)?.pre.is_empty() {
            return invalid("is based on a version that is no release");
        }
        match (parse_date(&self.date), parse_date(&self.expires)) {
            (Some(made), Some(last)) if made <= last => {}
            _ => return invalid("has an invalid date or expiry date"),
        }
        for (platform, asset) in &self.assets {
            if !valid_platform(platform) {
                return invalid("names an invalid platform");
            }
            if !valid_file_name(&asset.name) {
                return invalid("has an invalid file name");
            }
            if asset.size == 0 || asset.size > MAX_ASSET_SIZE {
                return invalid("has an invalid file size");
            }
            if !is_lower_hex(&asset.sha256, 64) || !is_lower_hex(&asset.signature, 128) {
                return invalid("has an invalid digest or signature");
            }
        }
        Ok(())
    }

    /// Whether the manifest has expired on the day `today`, with the same
    /// tolerance for a wrong clock as a release's.
    pub fn expired_on(&self, today: i64) -> bool {
        parse_date(&self.expires).is_none_or(|last| today > last + CLOCK_TOLERANCE_DAYS)
    }

    /// The manifest file: this manifest signed with the trial key `key`.
    pub fn signed(&self, key: &SigningKey) -> String {
        let text = serde_json::to_string_pretty(self).expect("a manifest is JSON");
        let mut message = TRIAL_MANIFEST_CONTEXT.to_vec();
        message.extend_from_slice(text.as_bytes());
        let signature = sign(key, &message);
        format!("{{\n\"manifest\": {text},\n\"signature\": \"{signature}\"\n}}\n")
    }

    /// Checks a downloaded file against the trial's file for `platform`:
    /// the signature of what the manifest says of it, its size, its SHA-256.
    pub fn verify_file(&self, platform: &str, path: &Path, keys: &TrustedKeys) -> Result<()> {
        if keys.is_empty() {
            return Err(UpdateError::NoTrialKey);
        }
        let asset = self.assets.get(platform).ok_or_else(|| {
            UpdateError::TrialFile("the trial has no file for this system".into())
        })?;
        let statement = trial_file_statement(
            &self.channel,
            &self.version,
            platform,
            asset.size,
            &asset.sha256,
        );
        if !keys.verifies(statement.as_bytes(), &asset.signature) {
            return Err(UpdateError::TrialFile(
                "its signature does not match MitCad's trial key".into(),
            ));
        }
        let (size, sha256) = digest_file(path)?;
        if size != asset.size {
            return Err(UpdateError::TrialFile(format!(
                "it has {size} bytes instead of {}",
                asset.size
            )));
        }
        if sha256 != asset.sha256 {
            return Err(UpdateError::TrialFile(
                "its SHA-256 differs from the trial's".into(),
            ));
        }
        Ok(())
    }
}

/// A trial's file for `platform`, signed with the trial key.
pub fn sign_trial_file(
    channel: &str,
    version: &str,
    platform: &str,
    path: &Path,
    key: &SigningKey,
) -> Result<TrialAsset> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let (size, sha256) = digest_file(path)?;
    let statement = trial_file_statement(channel, version, platform, size, &sha256);
    let signature = sign(key, statement.as_bytes());
    Ok(TrialAsset {
        name,
        size,
        sha256,
        signature,
    })
}

// ---------------------------------------------------------------------------
// What the channel's answer offers

/// The service's answer to `GET /app/channels/{channel}/manifest`.
#[derive(Deserialize)]
struct ChannelAnswer {
    #[serde(default)]
    build: Option<ChannelBuild>,
    #[serde(default)]
    manifest: Option<String>,
    #[serde(default)]
    running: Option<RunningBuild>,
}

#[derive(Deserialize)]
struct ChannelBuild {
    id: String,
    version: String,
    #[serde(default)]
    notes: Option<String>,
}

/// What the service knows of the running build.
#[derive(Deserialize, Serialize)]
struct RunningBuild {
    state: String,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Serialize)]
struct TrialOffer<'a> {
    status: Status,
    build: &'a str,
    version: &'a str,
    date: &'a str,
    expires: &'a str,
    expired: bool,
    kind: Option<TrialKind>,
    base: &'a str,
    notes: &'a str,
    asset: Option<&'a TrialAsset>,
    manifest: &'a str,
    running: Option<&'a RunningBuild>,
}

/// What a channel's answer offers the running trial (`trial_check` of the
/// C++ bridge): reads and verifies the build's manifest, checks that it is
/// the build the answer names, and compares versions. JSON `{"status":
/// "available" | "skipped" | "current", "build", "version", "date",
/// "expires", "expired", "kind", "base", "notes", "asset": {"name", "size",
/// "sha256", "signature"} or null, "manifest", "running": {"state":
/// "published" | "withdrawn" | "unknown", "reason"} or null}`; a channel
/// without a build is `current` with empty fields. The notes are the
/// service's text, not signed.
pub fn trial_check(
    answer: &[u8],
    keys: &str,
    channel: &str,
    current: &str,
    platform: &str,
    skipped: &str,
) -> Result<String> {
    trial_check_on(answer, keys, channel, current, platform, skipped, today())
}

/// [`trial_check`] on the day `today` (days since 1970-01-01).
pub fn trial_check_on(
    answer: &[u8],
    keys: &str,
    channel: &str,
    current: &str,
    platform: &str,
    skipped: &str,
    today: i64,
) -> Result<String> {
    let answer: ChannelAnswer = serde_json::from_slice(answer).map_err(|_| {
        UpdateError::Manifest("the trial channel's answer is not one this MitCad reads".into())
    })?;
    let running = answer.running.as_ref();
    let json =
        |offer: &TrialOffer<'_>| Ok(serde_json::to_string(offer).expect("a trial offer is JSON"));
    let (Some(build), Some(text)) = (&answer.build, &answer.manifest) else {
        return json(&TrialOffer {
            status: Status::Current,
            build: "",
            version: "",
            date: "",
            expires: "",
            expired: false,
            kind: None,
            base: "",
            notes: "",
            asset: None,
            manifest: "",
            running,
        });
    };
    let manifest = TrialManifest::read(text.as_bytes(), &TrustedKeys::parse(keys)?, channel)?;
    if manifest.version != build.version {
        return Err(UpdateError::Manifest(
            "the trial channel's answer names another version than its manifest".into(),
        ));
    }
    let newer = is_newer(&manifest.version, current)?;
    let expired = newer && manifest.expired_on(today);
    json(&TrialOffer {
        status: if !newer || expired {
            Status::Current
        } else if manifest.version == skipped {
            Status::Skipped
        } else {
            Status::Available
        },
        build: &build.id,
        version: &manifest.version,
        date: &manifest.date,
        expires: &manifest.expires,
        expired,
        kind: Some(manifest.kind),
        base: &manifest.base,
        notes: build.notes.as_deref().unwrap_or(""),
        asset: manifest.assets.get(platform),
        manifest: text,
        running,
    })
}

/// The application's check of a trial's download: the manifest read and
/// verified again, then the file.
pub fn verify_trial_download(
    manifest: &[u8],
    keys: &str,
    channel: &str,
    platform: &str,
    path: &Path,
) -> Result<()> {
    let keys = TrustedKeys::parse(keys)?;
    TrialManifest::read(manifest, &keys, channel)?.verify_file(platform, path, &keys)
}

/// Whether the release `release` has come out since the running trial was
/// made: newer than `base`, the release the channel's newest build was made
/// from, or, when that is not known (""), than the trial `current` itself.
pub fn release_since_trial(release: &str, base: &str, current: &str) -> Result<bool> {
    let release = parse_version(release)?;
    if !release.pre.is_empty() {
        return Ok(false);
    }
    let than = parse_version(if base.is_empty() { current } else { base })?;
    Ok(release.cmp_precedence(&than) == Ordering::Greater)
}
