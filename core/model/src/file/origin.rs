// SPDX-License-Identifier: MIT
//! Which trial version a design was last saved by (mitcad#5973): the
//! top-level `written_by` `{"version", "channel"}`, which only a trial
//! writes. A release leaves it out, so a design a release saved after the
//! trial is a release's again.
//!
//! A trial may save what a release does not read. So the first time a
//! trial of a channel saves over a design whose last writer is not of that
//! channel, the design as it was stays beside it as `<name> (before
//! trial).mitcad`; and a MitCad that cannot open a trial's design says that
//! a trial saved it.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::FileError;

/// The top-level field.
pub(super) const FIELD: &str = "written_by";

/// The trial that wrote a design file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct WrittenBy {
    version: String,
    channel: String,
}

impl WrittenBy {
    /// What this MitCad writes: None unless it is a trial.
    pub(super) fn this_program() -> Option<Self> {
        mitcad_appinfo::trial().map(|trial| Self {
            version: trial.version.clone(),
            channel: trial.channel.clone(),
        })
    }

    /// Takes the field out of a design file's object; one that names no
    /// trial is as if it were not there.
    pub(super) fn take(value: &mut serde_json::Value) -> Option<Self> {
        let field = value.as_object_mut()?.remove(FIELD)?;
        serde_json::from_value::<Self>(field)
            .ok()
            .filter(Self::is_trial)
    }

    fn is_trial(&self) -> bool {
        mitcad_appinfo::valid_trial_version(&self.version, &self.channel)
            && mitcad_appinfo::valid_channel(&self.channel)
    }

    /// The error of a design that cannot be read: that another trial saved
    /// it, when one did.
    pub(super) fn explain(writer: Option<&Self>, error: FileError) -> FileError {
        match (writer, &error) {
            (
                Some(writer),
                FileError::Version(_) | FileError::Schema(_) | FileError::Invalid(_),
            ) if Self::this_program().as_ref() != Some(writer) => {
                eprintln!("The design a trial version saved is not read: {error}");
                FileError::Trial(writer.channel.clone())
            }
            _ => error,
        }
    }
}

/// The part of a design file that tells its writer; the rest is skipped.
#[derive(Deserialize)]
struct Header {
    format: String,
    #[serde(default)]
    written_by: Option<serde_json::Value>,
}

/// Whether `text` is a design whose last writer is not a trial of
/// `channel`.
fn from_before(text: &[u8], channel: &str) -> bool {
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
    let Ok(header) = serde_json::from_slice::<Header>(text) else {
        return false; // no design file: nothing of a design is lost
    };
    header.format == super::FORMAT
        && header
            .written_by
            .and_then(|field| serde_json::from_value::<WrittenBy>(field).ok())
            .is_none_or(|writer| writer.channel != channel)
}

fn copy_name(stem: &str, number: u32) -> String {
    if number == 1 {
        format!("{stem} (before trial).mitcad")
    } else {
        format!("{stem} (before trial {number}).mitcad")
    }
}

/// Before a trial saves over the design at `path`: a copy of it as it is,
/// beside it, when its last writer is not this trial's channel. Returns the
/// copy. None for a release, a new file and a design this channel saved
/// before. An error when the copy cannot be made: the design is then not
/// saved over.
pub(super) fn keep_before_trial(path: &Path) -> Result<Option<PathBuf>, String> {
    let Some(trial) = mitcad_appinfo::trial() else {
        return Ok(None);
    };
    let text = match std::fs::read(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !from_before(&text, &trial.channel) {
        return Ok(None);
    }
    let stem = path
        .file_stem()
        .map_or_else(|| "Design".to_owned(), |s| s.to_string_lossy().into_owned());
    for number in 1.. {
        let copy = path.with_file_name(copy_name(&stem, number));
        // Never over a file that is there.
        let mut file = match std::fs::File::create_new(&copy) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // The same design kept before, by a save that then failed.
                if std::fs::read(&copy).is_ok_and(|kept| kept == text) {
                    return Ok(Some(copy));
                }
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        if let Err(e) = file.write_all(&text).and_then(|()| file.sync_all()) {
            drop(file);
            // Our own unfinished copy.
            let _ = std::fs::remove_file(&copy);
            return Err(e.to_string());
        }
        return Ok(Some(copy));
    }
    unreachable!("a number is free")
}
