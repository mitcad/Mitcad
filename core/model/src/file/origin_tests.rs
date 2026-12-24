// SPDX-License-Identifier: MIT
//! Designs a trial version saves (mitcad#5973): the trial it was written
//! by, the copy from before the trial, and what a MitCad says of a trial's
//! design it cannot read.

use mitcad_appinfo::testing::as_trial;

use super::*;
use crate::test_support::block;
use crate::testing::MockKernel;

const FIRST: &str = "0.95.0-simulation.20261221.1";
const SECOND: &str = "0.95.0-simulation.20261222.1";

/// A folder of the test's own, removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        Self(crate::testing::unique_temp_dir(name))
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn written_by(path: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(path).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap()["written_by"].clone()
}

fn save(document: &Document<MockKernel>, path: &Path) {
    document.save_file(path, FileFormat::Auto).unwrap();
}

#[test]
fn only_a_trial_names_itself_in_the_design() {
    let folder = Folder::new("trial-origin");
    let path = folder.0.join("Bracket.mitcad");
    let document = block().doc;
    save(&document, &path);
    assert!(written_by(&path).is_null());
    as_trial("simulation", FIRST, || save(&document, &path));
    assert_eq!(
        written_by(&path),
        serde_json::json!({"version": FIRST, "channel": "simulation"})
    );
    // A release reads it as any design, with nothing it does not know, and
    // makes it a release's again.
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert!(opened.unknown_fields().fields.is_empty());
    save(&opened, &path);
    assert!(written_by(&path).is_null());
}

#[test]
fn the_design_from_before_the_trial_is_kept_once() {
    let folder = Folder::new("trial-copy");
    let path = folder.0.join("Bracket.mitcad");
    let document = block().doc;
    save(&document, &path);
    let before = std::fs::read(&path).unwrap();
    assert_eq!(folder.files(), ["Bracket.mitcad"]);

    as_trial("simulation", FIRST, || {
        save(&document, &path);
        let copy = folder.0.join("Bracket (before trial).mitcad");
        assert_eq!(document.take_before_trial_copy(), Some(copy.clone()));
        assert_eq!(document.take_before_trial_copy(), None);
        assert_eq!(std::fs::read(&copy).unwrap(), before);
        // The trial's own design from now on.
        save(&document, &path);
    });
    // Its next version too.
    as_trial("simulation", SECOND, || save(&document, &path));
    assert_eq!(document.take_before_trial_copy(), None);
    assert_eq!(
        folder.files(),
        ["Bracket (before trial).mitcad", "Bracket.mitcad"]
    );

    // Another channel's trial did not write it; the copy there stays.
    as_trial("assembly", "0.95.0-assembly.20261222.1", || {
        save(&document, &path);
    });
    assert_eq!(
        folder.files(),
        [
            "Bracket (before trial 2).mitcad",
            "Bracket (before trial).mitcad",
            "Bracket.mitcad"
        ]
    );
    let first = folder.0.join("Bracket (before trial).mitcad");
    assert_eq!(std::fs::read(first).unwrap(), before);
}

#[test]
fn a_release_and_a_new_file_keep_no_copy() {
    let folder = Folder::new("trial-no-copy");
    let document = block().doc;
    let path = folder.0.join("Bracket.mitcad");
    save(&document, &path);
    save(&document, &path);
    as_trial("simulation", FIRST, || {
        save(&document, &folder.0.join("New.mitcad"));
    });
    assert_eq!(document.take_before_trial_copy(), None);
    assert_eq!(folder.files(), ["Bracket.mitcad", "New.mitcad"]);
}

#[test]
fn a_trials_design_that_cannot_be_read_says_so() {
    let text = as_trial("simulation", FIRST, || block().doc.to_json());
    let mut design: serde_json::Value = serde_json::from_str(&text).unwrap();
    // A feature only the trial knows.
    design["features"][0]["type"] = serde_json::json!("load_case");
    let read = |design: &serde_json::Value| load_state(&design.to_string()).map(|_| ());
    let error = read(&design).unwrap_err();
    assert_eq!(error, FileError::Trial("simulation".into()));
    assert_eq!(
        error.to_string(),
        "saved by MitCad Trial (simulation); it uses features this version does not know"
    );
    // The same for a file version of the future; the trial that wrote it
    // says what is wrong.
    let mut newer = design.clone();
    newer["version"] = serde_json::json!(99);
    assert_eq!(read(&newer), Err(FileError::Trial("simulation".into())));
    let own = as_trial("simulation", FIRST, || read(&design));
    assert!(!matches!(own, Ok(()) | Err(FileError::Trial(_))));
    // Nothing of a trial's name that is not one reaches the message.
    design["written_by"]["channel"] = serde_json::json!("a <b>name</b>");
    assert!(!matches!(read(&design), Ok(()) | Err(FileError::Trial(_))));
}
