// SPDX-License-Identifier: MIT
//! Files added to a report already sent (mitcad#7096, the service's
//! mitcad-cloud#194): `feedback_add_files`.
//!
//! One addition per report is under way at a time, kept in a folder of its
//! own (not the outbox: nothing sends it by itself). The entry has the
//! text, the files' names, sizes and hashes and how far their upload got,
//! not their bytes: the files are read where they are. An addition that was
//! interrupted (offline, cancelled, MitCad ended) goes on from there when
//! the same files and text are sent to the same report again; anything else
//! starts a new one. Every file added is private.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{
    Claim, ENTRY_FORMAT, Entry, EntryAttachment, GivenAttachment, NewReport, Policy, Visibility,
    attachments_json, check_attachments, display_name, entry_dirs, file_sha256, load, media_type,
    remove_entry, store,
};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::Service;

/// The longest text of an addition, as of an answer.
const MAX_TEXT: usize = 10_000;
/// An addition nobody finished is forgotten after a week (the service
/// removes its side sooner).
const FORGET_AFTER: u64 = 7 * 24 * 3600;

/// The request that records the addition at the service.
pub(super) fn request(entry: &Entry) -> Value {
    json!({"text": entry.report.text, "attachments": attachments_json(entry)})
}

/// Makes the entry of the files added to `issue`, or finds the one of the
/// same files and text that was interrupted; its folder and its claim.
/// Refused, before anything is sent, over the policy's limits.
pub(super) fn prepare(
    folder: &Path,
    service: &Service,
    issue: &str,
    text: &str,
    attachments: &[GivenAttachment],
    policy: &Policy,
) -> Result<(PathBuf, Claim)> {
    let text = text.trim();
    if attachments.is_empty() {
        return Err(CloudError::invalid("pick at least one file to add"));
    }
    if text.chars().count() > MAX_TEXT {
        return Err(CloudError::invalid(
            "the answer needs a text of at most 10000 characters",
        ));
    }
    check_attachments(attachments, policy, true)?;
    let files: Vec<EntryAttachment> = attachments.iter().map(described).collect::<Result<_>>()?;
    forget_old(folder);
    let key = crate::workcopy::sha256_hex(format!("{}\n{issue}", service.address).as_bytes());
    let dir = folder.join(key.get(..16).unwrap_or(&key));
    fs::create_dir_all(&dir).map_err(|e| CloudError::io("cannot make the reports' folder", &e))?;
    let Some(claim) = Claim::lock(&dir) else {
        return Err(CloudError::new(
            ErrorClass::Other,
            "files are being added to this report already",
        ));
    };
    let mut entry = Entry {
        format: ENTRY_FORMAT.to_owned(),
        service: service.address.clone(),
        created: crate::workcopy::now(),
        report: NewReport {
            kind: "other".to_owned(),
            title: String::new(),
            text: text.to_owned(),
            text_visibility: Visibility::Private,
            diagnostics: String::new(),
            diagnostics_visibility: Visibility::Private,
            duplicate_key: None,
            version: String::new(),
            platform: String::new(),
            contact: None,
            organisation_id: None,
        },
        attachments: files,
        report_id: None,
        issue_id: Some(issue.to_owned()),
    };
    if let Ok(interrupted) = load(&dir)
        && continues(&interrupted, &entry)
    {
        entry.report_id = interrupted.report_id;
        for (now, before) in entry.attachments.iter_mut().zip(interrupted.attachments) {
            now.upload_id = before.upload_id;
            now.offset = before.offset;
            now.complete = before.complete;
        }
    }
    store(&dir, &entry)?;
    Ok((dir, claim))
}

/// A file as the addition sends it, read where it is.
fn described(given: &GivenAttachment) -> Result<EntryAttachment> {
    let path = std::path::absolute(&given.path)
        .map_err(|e| CloudError::io("cannot read a file to attach", &e))?;
    let size = fs::metadata(&path)
        .map_err(|e| CloudError::io("cannot read a file to attach", &e))?
        .len();
    let name = display_name(given);
    Ok(EntryAttachment {
        // Joined to the entry's folder, an absolute path stays itself.
        file: path.to_string_lossy().into_owned(),
        media_type: media_type(&name).to_owned(),
        name,
        section: given.section,
        visibility: Visibility::Private,
        size,
        sha256: file_sha256(&path)?,
        upload_id: None,
        offset: 0,
        complete: false,
    })
}

/// Whether `now` sends what `before` began to.
fn continues(before: &Entry, now: &Entry) -> bool {
    before.service == now.service
        && before.issue_id == now.issue_id
        && before.report.text == now.report.text
        && before.attachments.len() == now.attachments.len()
        && before
            .attachments
            .iter()
            .zip(&now.attachments)
            .all(|(a, b)| {
                a.name == b.name
                    && a.section == b.section
                    && a.size == b.size
                    && a.sha256 == b.sha256
            })
}

/// Removes the additions nobody finished.
fn forget_old(folder: &Path) {
    let now = crate::workcopy::now();
    for dir in entry_dirs(folder) {
        let old = load(&dir).is_ok_and(|entry| entry.created.saturating_add(FORGET_AFTER) < now);
        if old && let Some(claim) = Claim::take(&dir) {
            remove_entry(&dir, &mut Some(claim));
        }
    }
}
