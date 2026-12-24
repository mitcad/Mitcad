// SPDX-License-Identifier: MIT
//! The files of a URDF package checked before the first is written
//! (mitcad#6158): folders not made yet are taken, an existing file only
//! with `overwrite`, and a link out of the workspace or the folders for
//! designs is refused wherever it stands in the package. The export itself
//! is tested by `tools/cli/mcp-test.py` (headless) and
//! `tools/ui-mcp-export-visible-test.sh` (live).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::{OVERWRITE_FIELD, is_folder_package_export, is_package_export, take_package_folders};
use crate::print_import::FOLDERS_FIELD;
use crate::workspace::Workspace;

/// Two folders of the test's own: the allowed one and one outside it.
struct Folders {
    root: PathBuf,
    allowed: PathBuf,
}

impl Folders {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "mitcad-package-export-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("allowed")).unwrap();
        fs::create_dir_all(root.join("outside")).unwrap();
        let root = fs::canonicalize(&root).unwrap();
        Self {
            allowed: root.join("allowed"),
            root,
        }
    }

    /// The allowed folder as the headless server's workspace and as the
    /// live application's folder for designs.
    fn servers(&self) -> [Workspace; 2] {
        let text = self.allowed.to_str().unwrap().to_owned();
        [
            Workspace::new(&text).unwrap(),
            Workspace::for_folders(&[text]).unwrap(),
        ]
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn refusal(workspace: &Workspace, file: &Path, overwrite: bool) -> String {
    workspace.check_package_file(file, overwrite).unwrap_err()
}

#[test]
fn a_package_is_new_or_replaced_with_overwrite() {
    let folders = Folders::new("new");
    let package = folders.allowed.join("arm");
    let urdf = package.join("urdf").join("arm.urdf");
    let manifest = package.join("package.xml");
    // Its folders are not there: the export makes them.
    for workspace in folders.servers() {
        for file in [&urdf, &manifest] {
            workspace.check_package_file(file, false).unwrap();
        }
        let outside = folders.root.join("outside").join("arm").join("package.xml");
        let error = refusal(&workspace, &outside, true);
        assert!(
            error.contains("leaves the MCP workspace")
                || error.contains("not in a folder for designs"),
            "{error}"
        );
    }
    fs::create_dir_all(&package).unwrap();
    fs::write(&manifest, b"existing").unwrap();
    for workspace in folders.servers() {
        workspace.check_package_file(&urdf, false).unwrap();
        let error = refusal(&workspace, &manifest, false);
        assert!(error.contains("already exists"), "{error}");
        workspace.check_package_file(&manifest, true).unwrap();
        // A folder where a file goes, and a file where a folder goes.
        let error = refusal(&workspace, &package, true);
        assert!(error.contains("not a regular file"), "{error}");
        refusal(&workspace, &manifest.join("arm.urdf"), true);
    }
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folders_is_refused_wherever_it_stands() {
    use std::os::unix::fs::symlink;

    let folders = Folders::new("links");
    let outside = folders.root.join("outside");
    fs::write(outside.join("package.xml"), b"outside").unwrap();
    let real = folders.allowed.join("real");
    fs::create_dir_all(&real).unwrap();
    let kept = folders.allowed.join("kept.txt");
    fs::write(&kept, b"kept").unwrap();
    // The package folder, a folder in it, a file in it, and a link that
    // leads nowhere.
    symlink(&outside, folders.allowed.join("linked")).unwrap();
    symlink(&outside, real.join("meshes")).unwrap();
    symlink(outside.join("package.xml"), real.join("package.xml")).unwrap();
    symlink(outside.join("missing"), folders.allowed.join("dangling")).unwrap();
    // Links that stay inside.
    symlink(&real, folders.allowed.join("inner")).unwrap();
    symlink(&kept, real.join("CMakeLists.txt")).unwrap();
    let [headless, live] = folders.servers();
    for file in [
        "linked/package.xml",
        "linked/urdf/arm.urdf",
        "real/meshes/base_link.stl",
        "real/package.xml",
        "inner/meshes/base_link.stl",
        "dangling/package.xml",
        "dangling/urdf/arm.urdf",
    ] {
        let file = folders.allowed.join(file);
        refusal(&headless, &file, true);
        refusal(&live, &file, true);
    }
    let through = folders.allowed.join("linked/urdf/arm.urdf");
    assert_eq!(
        refusal(&headless, &through, true),
        "path leaves the MCP workspace"
    );
    let error = refusal(&live, &through, true);
    assert!(error.contains("not in a folder for designs"), "{error}");
    // As the servers' other outputs: a linked folder that stays inside is
    // followed; a linked file that does, headless only.
    let inner = folders.allowed.join("inner/urdf/arm.urdf");
    headless.check_package_file(&inner, true).unwrap();
    live.check_package_file(&inner, true).unwrap();
    let linked_file = real.join("CMakeLists.txt");
    headless.check_package_file(&linked_file, true).unwrap();
    let error = refusal(&live, &linked_file, true);
    assert!(error.contains("not a regular file"), "{error}");
}

#[test]
fn the_applications_fields_are_taken_out_of_the_command() {
    let folders = Folders::new("fields");
    let plain = json!({"cmd": "export", "path": "arm.urdf", "format": "urdf"});
    assert!(is_package_export(&plain));
    assert!(!is_folder_package_export(&plain));
    assert!(!is_package_export(
        &json!({"cmd": "export", "path": "arm.stl", "format": "stl"})
    ));
    assert!(!is_package_export(&json!([plain])));
    for overwrite in [false, true] {
        let mut command = plain.clone();
        command[FOLDERS_FIELD] = json!([folders.allowed.to_str().unwrap()]);
        command[OVERWRITE_FIELD] = json!(overwrite);
        assert!(is_folder_package_export(&command));
        let (workspace, given) = take_package_folders(&mut command).unwrap();
        assert_eq!(given, overwrite);
        assert_eq!(command, plain);
        workspace
            .check_package_file(&folders.allowed.join("arm").join("package.xml"), given)
            .unwrap();
    }
}
