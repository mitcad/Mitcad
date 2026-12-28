// SPDX-License-Identifier: MIT
//! The check a program makes right before a design file is replaced
//! (mitcad#5703): `mitcad-cli` asks whether the destination is open in a
//! running MitCad (the owner file beside it, `app/files/DesignOwner.hpp`)
//! or held by someone else's edit lock in a project, and refuses the
//! write then. The application registers none: its own windows take the
//! owner file and compare the file before they save
//! (`app/files/MainWindowAutosave.cpp`).
//!
//! The guard is the process's, set once at start; every design writer
//! asks it immediately before it replaces the file, after everything that
//! takes long (computing, drawing the preview, compressing the B-rep
//! data), so that a design opened meanwhile is found: [`Document::save_file`]
//! and the saves built on it, `save_as_single_body`, a project's version
//! restore and the headless MCP server's `document_save`. A save into a
//! project writes the new files of the project's store only after the
//! guard let it through (mitcad#5718, `held_store.rs`): a refused save
//! leaves nothing behind.
//!
//! A writer that acts for a person of its own (`version restore --author`)
//! names them with [`check_design_write_by`]: a project's edit lock is then
//! that person's command-line session's (mitcad#5718); without one it is
//! the session of git's configured author.
//!
//! [`Document::save_file`]: crate::Document::save_file

use std::path::Path;
use std::sync::{Arc, RwLock};

/// Why the file at the path must not be written (`Err`, a message for
/// people that names the destination and what to do), or `Ok`. The second
/// argument is the person the write is made for ("Name <email>", as the
/// versions' `author`), when the writer names one.
pub type DesignWriteGuard = dyn Fn(&Path, Option<&str>) -> Result<(), String> + Send + Sync;

static GUARD: RwLock<Option<Arc<DesignWriteGuard>>> = RwLock::new(None);

/// Sets the process's guard (None: every write goes on, as without one).
pub fn set_design_write_guard(guard: Option<Arc<DesignWriteGuard>>) {
    *GUARD
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = guard;
}

/// Asks the process's guard about replacing the design file at `path`:
/// `Err` with its message when the write must not happen. Without a guard
/// always `Ok`.
pub fn check_design_write(path: &Path) -> Result<(), String> {
    check_design_write_by(path, None)
}

/// [`check_design_write`] for a write made for `author` ("Name <email>"),
/// whose command-line session a project's edit lock is compared with
/// (mitcad#5718).
pub fn check_design_write_by(path: &Path, author: Option<&str>) -> Result<(), String> {
    let guard = GUARD
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    match guard {
        Some(guard) => guard(path, author),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The guard is the process's: the tests that set it take turns.
    pub(crate) static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn without_a_guard_every_write_goes_on() {
        let _turn = TURN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        set_design_write_guard(None);
        assert_eq!(check_design_write(Path::new("any.mitcad")), Ok(()));
    }

    #[test]
    fn a_guard_answers_for_the_destination() {
        let _turn = TURN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        set_design_write_guard(Some(Arc::new(|path: &Path, _: Option<&str>| {
            if path.ends_with("open.mitcad") {
                Err(format!("{} is open", path.display()))
            } else {
                Ok(())
            }
        })));
        assert_eq!(check_design_write(Path::new("free.mitcad")), Ok(()));
        assert_eq!(
            check_design_write(Path::new("open.mitcad")),
            Err("open.mitcad is open".to_owned())
        );
        set_design_write_guard(None);
        assert_eq!(check_design_write(Path::new("open.mitcad")), Ok(()));
    }

    /// The person a write is made for reaches the guard (mitcad#5718);
    /// check_design_write names none.
    #[test]
    fn the_author_reaches_the_guard() {
        let _turn = TURN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Only this test's own path: the tests beside it save designs.
        set_design_write_guard(Some(Arc::new(|path: &Path, author: Option<&str>| {
            if path == Path::new("a.mitcad") {
                Err(author.unwrap_or("nobody").to_owned())
            } else {
                Ok(())
            }
        })));
        let named = check_design_write_by(Path::new("a.mitcad"), Some("A <a@example.invalid>"));
        let unnamed = check_design_write(Path::new("a.mitcad"));
        set_design_write_guard(None);
        assert_eq!(named, Err("A <a@example.invalid>".to_owned()));
        assert_eq!(unnamed, Err("nobody".to_owned()));
    }

    /// A refused save leaves the file's bytes as they were and says why
    /// in the guard's words; once the guard lets it, the same save writes.
    #[test]
    fn a_refused_save_leaves_the_file_as_it_was() {
        let _turn = TURN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = crate::testing::unique_temp_dir("write-guard");
        let path = dir.join("open.mitcad");
        let before = b"{\"held\": \"by a running MitCad\"}".to_vec();
        std::fs::write(&path, &before).unwrap();
        let guarded = path.clone();
        set_design_write_guard(Some(Arc::new(move |target: &Path, _: Option<&str>| {
            if target == guarded.as_path() {
                Err(format!("{} is open in MitCad", target.display()))
            } else {
                Ok(())
            }
        })));
        let doc = crate::test_support::block().doc;
        let refused = doc.save_file(&path, super::super::FileFormat::Single);
        let other = doc.save_file(&dir.join("free.mitcad"), super::super::FileFormat::Single);
        set_design_write_guard(None);
        let error = refused.expect_err("the save is refused").to_string();
        assert!(error.contains("is open in MitCad"), "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(other.is_ok(), "{other:?}");
        // Nothing beside it either: no temporary file was left.
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        doc.save_file(&path, super::super::FileFormat::Single)
            .unwrap();
        assert_ne!(std::fs::read(&path).unwrap(), before);
    }

    /// The files under `dir`, relative and sorted.
    fn files(dir: &Path) -> Vec<String> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                    out.push(relative.replace('\\', "/"));
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    /// A refused save into a project writes no B-rep file into the
    /// project's store either (mitcad#5718): the files the design would
    /// refer to wait until the guard lets the save through, by Save and by
    /// the stamped save of the application alike.
    #[test]
    fn a_refused_project_save_leaves_the_store_as_it_was() {
        use super::super::{FileFormat, Project, SaveStamp, brep_path};
        use crate::features::Brep;
        use crate::sha256::Sha256;
        let _turn = TURN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = crate::testing::unique_temp_dir("write-guard-project");
        Project::init(&root).unwrap();
        let before = files(&root);
        let path = root.join("open.mitcad");
        let mut doc = crate::test_support::block().doc;
        let data = serde_json::to_value(Brep::new(b"6 bolt".to_vec())).unwrap();
        doc.add_feature(
            &crate::test_support::def(
                serde_json::json!({"type": "base", "bodies": [{"name": "Bolt", "brep": data}]}),
            ),
            None,
        )
        .unwrap();
        let guarded = path.clone();
        set_design_write_guard(Some(Arc::new(move |target: &Path, _: Option<&str>| {
            if target == guarded.as_path() {
                Err(format!("{} is open in MitCad", target.display()))
            } else {
                Ok(())
            }
        })));
        let saved = doc.save_file(&path, FileFormat::Auto);
        let stamped = doc.save_file_stamped(&path, FileFormat::Auto, &SaveStamp::now());
        set_design_write_guard(None);
        assert!(saved.is_err() && stamped.is_err(), "{saved:?} {stamped:?}");
        assert_eq!(files(&root), before);
        // Let through: the design and its B-rep file.
        doc.save_file(&path, FileFormat::Auto).unwrap();
        let after = files(&root);
        for written in [brep_path(&Sha256::of(b"6 bolt")), "open.mitcad".to_owned()] {
            assert!(after.contains(&written), "{written} not in {after:?}");
        }
    }
}
