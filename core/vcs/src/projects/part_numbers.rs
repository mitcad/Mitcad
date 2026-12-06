// SPDX-License-Identifier: MIT
//! A project's part numbers (mitcad#3538): the own part numbers its design
//! files store (`part_numbers`), and numbers of its sequence given out
//! (`reserve_part_numbers`): numbers no design of the project uses yet nor
//! the caller names (the unsaved designs' numbers), the sequence's next
//! number raised in the marker and recorded as a version, so that a
//! number is never given twice. Two reservations on this computer at once
//! take turns (a lock file in `.mitcad/local`); two on different computers
//! both change the marker's next number, so the second to sync meets a
//! conflict the sync reports, never a number given twice in silence.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mitcad_model::file::part_numbering::{number_key, stored_part_numbers};
use mitcad_model::file::settings::{ProjectSettings, write_shared};
use mitcad_model::file::{LOCAL_DIR, PROJECT_MARKER};
use serde_json::{Value, json};

use super::inspect::designs_in;
use crate::{ProjectRepo, VcsError, io_error};

/// The lock file of a reservation on this computer.
const LOCK_FILE: &str = "part-numbers.lock";
/// How long a reservation waits for another one on this computer.
const LOCK_WAIT: Duration = Duration::from_secs(5);
/// A lock file older than this was left by a reservation that ended
/// without removing it.
const STALE_LOCK: Duration = Duration::from_secs(120);
/// A design file larger than this is not read for its numbers.
const MAX_DESIGN_SIZE: u64 = 256 << 20;

/// The lock of a reservation, removed when dropped.
struct ReservationLock(PathBuf);

impl ReservationLock {
    fn take(root: &Path) -> Result<Self, VcsError> {
        let folder = root.join(LOCAL_DIR);
        fs::create_dir_all(&folder).map_err(|e| io_error("create", &folder, e))?;
        let path = folder.join(LOCK_FILE);
        let start = Instant::now();
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > STALE_LOCK);
                    if stale {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    if start.elapsed() > LOCK_WAIT {
                        return Err(VcsError::Command(
                            "part numbers are being given out in another window: try again in a \
                             moment"
                                .to_owned(),
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(io_error("create", &path, e)),
            }
        }
    }
}

impl Drop for ReservationLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The own part numbers of the designs under `root`: `{design, owner,
/// number}` each, by design path.
pub(crate) fn project_part_numbers(root: &Path) -> Vec<Value> {
    let (mut designs, _) = designs_in(root);
    designs.sort_by(|a, b| a.path.cmp(&b.path));
    let mut numbers = Vec::new();
    for design in designs {
        let file = root.join(&design.path);
        let Ok(metadata) = fs::metadata(&file) else {
            continue;
        };
        if metadata.len() > MAX_DESIGN_SIZE {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        for (owner, number) in stored_part_numbers(&text) {
            numbers.push(json!({"design": design.path, "owner": owner, "number": number}));
        }
    }
    numbers
}

impl ProjectRepo {
    /// Runs a part number command: its answer, None when `name` is not one.
    pub(crate) fn part_number_command(
        &self,
        name: &str,
        command: &Value,
    ) -> Result<Option<Value>, VcsError> {
        Ok(Some(match name {
            "part_numbers" => {
                // The designs are read only while the project numbers its
                // parts: their numbers are checked against then.
                let (settings, _) = ProjectSettings::read(self.root());
                let numbering = settings.shared.part_numbering.as_ref();
                let numbers = match numbering {
                    Some(_) => project_part_numbers(self.root()),
                    None => Vec::new(),
                };
                json!({
                    "numbering": numbering.map(|n| n.to_json()),
                    "numbers": numbers,
                })
            }
            "reserve_part_numbers" => self.reserve_part_numbers(command)?,
            _ => return Ok(None),
        }))
    }

    /// `reserve_part_numbers`: `count` numbers of the project's sequence
    /// that neither a design of the project stores nor `used` names, the
    /// sequence's next number moved past them in the marker and recorded
    /// as the version `Reserve part numbers <first> to <last>` (by
    /// `author`). An error while part numbering is off.
    fn reserve_part_numbers(&self, command: &Value) -> Result<Value, VcsError> {
        let invalid = |problem: String| VcsError::Command(problem);
        let count = command
            .get("count")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("\"count\" is a whole number".to_owned()))?;
        let count = usize::try_from(count).map_err(|_| invalid("too many numbers".to_owned()))?;
        let mut used: BTreeSet<String> = BTreeSet::new();
        match command.get("used") {
            None | Some(Value::Null) => {}
            Some(Value::Array(numbers)) => {
                for number in numbers {
                    let number = number
                        .as_str()
                        .ok_or_else(|| invalid("\"used\" are text".to_owned()))?;
                    used.insert(number_key(number));
                }
            }
            Some(_) => return Err(invalid("\"used\" must be a list".to_owned())),
        }
        // The author is needed before anything is written.
        let author = if count > 0 {
            Some(self.author(command)?)
        } else {
            None
        };
        let _lock = ReservationLock::take(self.root())?;
        let (mut settings, _) = ProjectSettings::read(self.root());
        let Some(numbering) = settings.shared.part_numbering.as_mut() else {
            return Err(invalid(
                "part numbering is off: turn it on in Project Settings first".to_owned(),
            ));
        };
        for entry in project_part_numbers(self.root()) {
            if let Some(number) = entry["number"].as_str() {
                used.insert(number_key(number));
            }
        }
        let numbers = numbering.reserve(count, &used).map_err(invalid)?;
        let next = numbering.next;
        let mut commit = None;
        if let (Some(author), Some(first), Some(last)) = (author, numbers.first(), numbers.last()) {
            let marker = self.root().join(PROJECT_MARKER);
            write_shared(self.root(), &settings.shared)
                .map_err(|e| io_error("write", &marker, e))?;
            let message = if first == last {
                format!("Reserve part number {first}")
            } else {
                format!("Reserve part numbers {first} to {last}")
            };
            commit = self.commit(&[marker], &message, &author)?.commit;
        }
        Ok(json!({"numbers": numbers, "next": next, "commit": commit}))
    }
}
