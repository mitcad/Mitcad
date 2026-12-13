// SPDX-License-Identifier: MIT
//! A live agent's print import (mitcad#4404): its sources are read only
//! from the folders for designs, by the rules `document_open` reads with,
//! and the import goes into the design only; a preset's inherited presets
//! too (mitcad#4488). The headless workspace keeps its own words. The
//! import into a design on the real kernel is the UI test
//! `tools/ui-mcp-print-import-test.sh`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::print_import::{
    FOLDERS_FIELD, PreparationBudget, is_folder_print_import, take_folder_workspace,
    validate_live_print_import,
};
use crate::workspace::{Workspace, shown};

/// A folder of the test's own, empty, under the system's temporary folder.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "mitcad-live-print-import-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(fs::canonicalize(&path).unwrap())
    }

    fn file(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn text(&self) -> String {
        self.0.to_str().unwrap().to_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn workspace(folders: &[&Folder]) -> Workspace {
    let listed: Vec<String> = folders.iter().map(|folder| folder.text()).collect();
    Workspace::for_folders(&listed).unwrap()
}

fn prepare(workspace: &Workspace, command: Value) -> Result<Value, String> {
    let mut budget = PreparationBudget::new(None);
    workspace
        .prepare_print_import(&command, &mut budget)
        .map(|(command, _)| command)
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

#[test]
fn no_folder_allowed_is_refused_in_the_applications_words() {
    let error = Workspace::for_folders(&[]).err().unwrap();
    assert_eq!(
        error,
        "No folder for designs is allowed: add one in Preferences › AI Assistants."
    );
}

#[test]
fn a_source_is_read_from_any_folder_for_designs() {
    let first = Folder::new("first");
    let second = Folder::new("second");
    let plate = first.file("plates/plate.3mf", b"first plate");
    let other = second.file("other.3mf", b"second plate");
    let folders = workspace(&[&first, &second]);
    // A relative path is relative to the first folder.
    let command = prepare(
        &folders,
        json!({"cmd": "import_print_profile", "path": "plates/plate.3mf"}),
    )
    .unwrap();
    assert_eq!(command["path"], text(&plate), "{command}");
    // An absolute path in another folder, into the design.
    let command = prepare(
        &folders,
        json!({"cmd": "import_print_profile", "path": text(&other), "into": "design"}),
    )
    .unwrap();
    assert_eq!(command["path"], text(&other), "{command}");
}

#[test]
fn a_path_outside_the_folders_is_refused_in_words() {
    let allowed = Folder::new("allowed");
    let outside = Folder::new("outside");
    let file = outside.file("plate.3mf", b"outside plate");
    let folders = workspace(&[&allowed]);
    let error = prepare(
        &folders,
        json!({"cmd": "import_print_profile", "path": text(&file)}),
    )
    .unwrap_err();
    // The refusal names the folders as the application shows them.
    assert!(
        error.contains("is not in a folder for designs") && error.contains(&shown(&allowed.0)),
        "{error}"
    );
    // '..' is refused before anything is looked at.
    allowed.file("plates/plate.3mf", b"plate");
    let error = prepare(
        &folders,
        json!({"cmd": "import_print_profile", "path": "plates/../plates/plate.3mf"}),
    )
    .unwrap_err();
    assert_eq!(error, "Paths must be nonempty and cannot contain '..'.");
    // A file that is not there.
    let error = prepare(
        &folders,
        json!({"cmd": "import_print_profile", "path": "missing.3mf"}),
    )
    .unwrap_err();
    assert!(error.ends_with("does not exist."), "{error}");
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folders_is_refused() {
    let allowed = Folder::new("linked");
    let outside = Folder::new("link-target");
    let file = outside.file("plate.3mf", b"outside plate");
    std::os::unix::fs::symlink(&file, allowed.0.join("plate.3mf")).unwrap();
    std::os::unix::fs::symlink(&outside.0, allowed.0.join("presets")).unwrap();
    let folders = workspace(&[&allowed]);
    let error = prepare(
        &folders,
        json!({"cmd": "import_print_profile", "path": "plate.3mf"}),
    )
    .unwrap_err();
    assert!(error.contains("is not in a folder for designs"), "{error}");
    // A preset folder that links out of them.
    let error = prepare(
        &folders,
        json!({"cmd": "import_slicer_presets", "dialect": "orcaslicer", "folder": "presets",
               "presets": []}),
    )
    .unwrap_err();
    assert!(error.contains("is not in a folder for designs"), "{error}");
}

#[test]
fn a_preset_folder_outside_the_folders_is_refused() {
    let allowed = Folder::new("presets-allowed");
    let outside = Folder::new("presets-outside");
    let preset = outside.file("user/default/machine/Printer.json", b"{}");
    let folders = workspace(&[&allowed]);
    let error = prepare(
        &folders,
        json!({"cmd": "import_slicer_presets", "dialect": "orcaslicer", "folder": outside.text(),
               "presets": [{"path": text(&preset)}]}),
    )
    .unwrap_err();
    assert!(error.contains("is not in a folder for designs"), "{error}");
    // A preset folder in them, with a selected preset outside them.
    allowed.file("user/default/machine/Mine.json", b"{}");
    let error = prepare(
        &folders,
        json!({"cmd": "import_slicer_presets", "dialect": "orcaslicer", "folder": allowed.text(),
               "presets": [{"path": text(&preset)}]}),
    )
    .unwrap_err();
    assert!(error.contains("is not in a folder for designs"), "{error}");
}

/// A user's printer preset that inherits the system preset `Base printer`.
const MINE: &[u8] = br#"{"name": "Mine", "type": "machine", "inherits": "Base printer",
    "printer_model": "Test printer"}"#;
/// The system preset it inherits.
const BASE: &[u8] = br#"{"name": "Base printer", "type": "machine",
    "nozzle_diameter": ["0.4"]}"#;
const MINE_PATH: &str = "slicer/user/default/machine/Mine.json";
const BASE_PATH: &str = "slicer/system/Vendor/machine/Base.json";

/// The selected preset `Mine` as both print imports read it: the file
/// alone (its slicer folder found above it) and with its slicer folder.
fn inheriting_imports(allowed: &Folder) -> [Value; 2] {
    [
        json!({"cmd": "import_print_profile", "path": MINE_PATH}),
        json!({"cmd": "import_slicer_presets", "dialect": "orcaslicer",
               "folder": allowed.0.join("slicer").to_str().unwrap(),
               "presets": [{"path": MINE_PATH}]}),
    ]
}

#[test]
fn an_inherited_preset_in_the_folders_is_read() {
    let allowed = Folder::new("inherited-in");
    allowed.file(MINE_PATH, MINE);
    allowed.file(BASE_PATH, BASE);
    let folders = workspace(&[&allowed]);
    for command in inheriting_imports(&allowed) {
        let mut budget = PreparationBudget::new(None);
        folders
            .prepare_print_import(&command, &mut budget)
            .unwrap_or_else(|e| panic!("{command}: {e}"));
    }
}

#[test]
fn an_inherited_preset_outside_the_folders_is_not_read() {
    let allowed = Folder::new("inherited-out");
    let outside = Folder::new("inherited-elsewhere");
    allowed.file(MINE_PATH, MINE);
    // The base is only in another slicer folder, outside the folders for
    // designs, as an installed slicer's would be: the import never looks
    // there.
    outside.file(BASE_PATH, BASE);
    let folders = workspace(&[&allowed]);
    for command in inheriting_imports(&allowed) {
        let error = prepare(&folders, command.clone()).unwrap_err();
        assert!(
            error.contains("inherited preset Base printer is missing"),
            "{command}: {error}"
        );
    }
}

#[cfg(unix)]
#[test]
fn an_inherited_preset_linked_from_outside_the_folders_is_refused() {
    let outside = Folder::new("inherited-link-target");
    let base = outside.file(BASE_PATH, BASE);
    // The base preset's file is a link out of the folders for designs.
    let linked_file = Folder::new("inherited-file-link");
    linked_file.file(MINE_PATH, MINE);
    fs::create_dir_all(linked_file.0.join("slicer/system/Vendor/machine")).unwrap();
    std::os::unix::fs::symlink(&base, linked_file.0.join(BASE_PATH)).unwrap();
    // The base preset's vendor folder is a link out of them.
    let linked_folder = Folder::new("inherited-folder-link");
    linked_folder.file(MINE_PATH, MINE);
    fs::create_dir_all(linked_folder.0.join("slicer/system")).unwrap();
    std::os::unix::fs::symlink(
        outside.0.join("slicer/system/Vendor"),
        linked_folder.0.join("slicer/system/Vendor"),
    )
    .unwrap();
    for allowed in [&linked_file, &linked_folder] {
        let folders = workspace(&[allowed]);
        for command in inheriting_imports(allowed) {
            let error = prepare(&folders, command.clone()).unwrap_err();
            assert!(
                error.contains("is not in a folder for designs"),
                "{command}: {error}"
            );
        }
    }
}

#[test]
fn the_live_import_goes_into_the_design_only() {
    for command in [
        json!({"cmd": "import_print_profile", "path": "plate.3mf"}),
        json!({"cmd": "import_print_profile", "path": "plate.3mf", "into": "design",
               "as": "imported"}),
        json!({"cmd": "import_slicer_presets", "dialect": "orcaslicer", "folder": "presets",
               "presets": [{"path": "presets/user/default/machine/Printer.json"}]}),
    ] {
        validate_live_print_import(&command).unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    for (command, words) in [
        (
            json!({"cmd": "import_print_profile", "path": "plate.3mf", "into": "user"}),
            "design only",
        ),
        (
            json!({"cmd": "import_print_profile", "path": "plate.3mf", "into": "project"}),
            "design only",
        ),
        (
            json!({"cmd": "import_print_profile", "path": "plate.3mf", "project": "/elsewhere"}),
            "design only",
        ),
        (
            json!({"cmd": "import_slicer_presets", "dialect": "orcaslicer", "folder": "presets",
                   "presets": [], "into": "user"}),
            "design only",
        ),
        // The folders are the application's to give, never the agent's.
        (
            json!({"cmd": "import_print_profile", "path": "plate.3mf", "mcp_folders": ["/"]}),
            "mcp_folders",
        ),
        (
            json!({"cmd": "import_print_profile", "path": {"ref": "earlier.path"}}),
            "no references",
        ),
    ] {
        let error = validate_live_print_import(&command).unwrap_err();
        assert!(error.contains(words), "{command}: {error}");
    }
}

#[test]
fn only_an_import_the_application_gave_folders_is_run_from_them() {
    assert!(is_folder_print_import(&json!({
        "cmd": "import_print_profile", "path": "plate.3mf", "mcp_folders": ["/designs"]})));
    assert!(!is_folder_print_import(
        &json!({"cmd": "import_print_profile", "path": "plate.3mf"})
    ));
    assert!(!is_folder_print_import(
        &json!({"cmd": "recompute", "mcp_folders": ["/designs"]})
    ));
}

#[test]
fn the_folders_the_application_gave_are_the_workspace() {
    let allowed = Folder::new("given");
    let plate = allowed.file("plate.3mf", b"plate");
    let mut command = json!({"cmd": "import_print_profile", "path": "plate.3mf", FOLDERS_FIELD: [allowed.text()]});
    let folders = take_folder_workspace(&mut command).unwrap();
    // The field is the application's: the import does not see it.
    assert!(command.get(FOLDERS_FIELD).is_none(), "{command}");
    let command = prepare(&folders, command).unwrap();
    assert_eq!(command["path"], text(&plate), "{command}");
    for folders in [json!("/designs"), json!([1]), Value::Null] {
        let mut command = json!({"cmd": "import_print_profile", "path": "plate.3mf"});
        if !folders.is_null() {
            command[FOLDERS_FIELD] = folders;
        }
        let error = take_folder_workspace(&mut command).err().unwrap();
        assert_eq!(error, "mcp_folders must be a list of folders", "{command}");
    }
    let mut command = json!({"cmd": "import_print_profile", "path": "plate.3mf",
                             FOLDERS_FIELD: []});
    let error = take_folder_workspace(&mut command).err().unwrap();
    assert!(
        error.starts_with("No folder for designs is allowed"),
        "{error}"
    );
}

#[test]
fn the_headless_workspace_keeps_its_words() {
    let root = Folder::new("headless");
    let outside = Folder::new("headless-outside");
    let file = outside.file("plate.3mf", b"outside plate");
    let headless = Workspace::new(&root.text()).unwrap();
    let error = prepare(
        &headless,
        json!({"cmd": "import_print_profile", "path": text(&file)}),
    )
    .unwrap_err();
    assert_eq!(error, "path leaves the MCP workspace");
    let error = prepare(
        &headless,
        json!({"cmd": "import_print_profile", "path": "a/../plate.3mf"}),
    )
    .unwrap_err();
    assert_eq!(error, "paths must be nonempty and cannot contain '..'");
}
