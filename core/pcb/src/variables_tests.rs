// SPDX-License-Identifier: MIT
//! The values of model paths' variables besides the environment's
//! (mitcad#3110): MitCad's own folders for variables, the board editor's
//! common settings (`kicad_common.json`) and the third-party libraries'
//! default folders, in their order, on a computer made of lists.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::*;

const BOARD_DIR: &str = "/boards/demo";

/// A computer: its files, its environment, its folders' subfolders and
/// MitCad's and the editor's values of variables.
#[derive(Default)]
struct Computer {
    files: Vec<PathBuf>,
    env: Vec<(String, String)>,
    folders: Vec<(PathBuf, Vec<String>)>,
    mapped: Vec<(&'static str, &'static str)>,
    settings: Vec<(&'static str, &'static str)>,
}

impl Computer {
    fn file(mut self, path: &str) -> Self {
        self.files.push(PathBuf::from(path));
        self
    }

    fn env(mut self, name: &str, value: &str) -> Self {
        self.env.push((name.to_owned(), value.to_owned()));
        self
    }

    fn folder(mut self, path: &str, subfolders: &[&str]) -> Self {
        self.folders.push((
            PathBuf::from(path),
            subfolders.iter().map(|s| (*s).to_owned()).collect(),
        ));
        self
    }

    fn mapped(mut self, name: &'static str, folder: &'static str) -> Self {
        self.mapped.push((name, folder));
        self
    }

    fn setting(mut self, name: &'static str, value: &'static str) -> Self {
        self.settings.push((name, value));
        self
    }

    fn find(&self, path: &str) -> ModelFile {
        let map = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        let variables = PathVariables {
            mapped: map(&self.mapped),
            settings: map(&self.settings),
        };
        let env = |name: &str| {
            self.env
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        };
        let exists = |p: &Path| self.files.iter().any(|f| f == p);
        let subfolders = |p: &Path| {
            self.folders
                .iter()
                .find(|(f, _)| f == p)
                .map(|(_, s)| s.clone())
                .unwrap_or_default()
        };
        find_model_in(
            path,
            Path::new(BOARD_DIR),
            &ModelSearch {
                env: &env,
                variables: &variables,
                exists: &exists,
                subfolders: &subfolders,
            },
        )
    }
}

fn found(path: &str) -> ModelFile {
    ModelFile::Found(PathBuf::from(path))
}

#[test]
fn a_third_party_variable_of_the_editor_settings_finds_its_model_without_the_environment() {
    let computer = Computer::default()
        .file("/libs/antenna/3d/ANT.step")
        .file("/libs/easy/models/SOT23.step");
    // Without the settings the variable is not set.
    assert_eq!(
        computer.find("${ANT3DMDL}/3d/ANT.step"),
        ModelFile::Unset("ANT3DMDL".to_owned())
    );
    let computer = computer
        .setting("ANT3DMDL", "/libs/antenna")
        .setting("EASYEDA2KICAD", "/libs/easy");
    assert_eq!(
        computer.find("${ANT3DMDL}/3d/ANT.step"),
        found("/libs/antenna/3d/ANT.step")
    );
    // The STEP file beside a VRML one, through the settings' folder too.
    assert_eq!(
        computer.find("$(EASYEDA2KICAD)/models/SOT23.wrl"),
        found("/libs/easy/models/SOT23.step")
    );
}

#[test]
fn mitcad_s_folder_comes_before_the_settings_and_the_environment_before_both() {
    let computer = Computer::default()
        .file("/env/parts/X.step")
        .file("/mitcad/parts/X.step")
        .file("/editor/parts/X.step")
        .file("/editor/parts/Y.step")
        .mapped("MY_PARTS", "/mitcad")
        .setting("MY_PARTS", "/editor");
    assert_eq!(
        computer.find("${MY_PARTS}/parts/X.step"),
        found("/mitcad/parts/X.step")
    );
    // A model only the settings' folder has is found there.
    assert_eq!(
        computer.find("${MY_PARTS}/parts/Y.step"),
        found("/editor/parts/Y.step")
    );
    // A blank folder of MitCad's counts as none.
    let blank = Computer::default()
        .file("/editor/parts/X.step")
        .mapped("MY_PARTS", "  ")
        .setting("MY_PARTS", "/editor");
    assert_eq!(
        blank.find("${MY_PARTS}/parts/X.step"),
        found("/editor/parts/X.step")
    );
    // The environment's value is taken as it is.
    let computer = computer.env("MY_PARTS", "/env");
    assert_eq!(
        computer.find("${MY_PARTS}/parts/X.step"),
        found("/env/parts/X.step")
    );
    assert_eq!(
        computer.find("${MY_PARTS}/parts/Y.step"),
        ModelFile::Missing
    );
}

const WIN9: &str = "C:/Program Files/KiCad/9.0/share/kicad/3dmodels";

#[test]
fn mitcad_s_folder_points_a_library_variable_elsewhere_the_installed_library_last() {
    let own = "/opt/kicad-libs/3dmodels/P.3dshapes/X.step";
    let installed_x = format!("{WIN9}/P.3dshapes/X.step");
    let installed_y = format!("{WIN9}/P.3dshapes/Y.step");
    let computer = Computer::default()
        .file(own)
        .file(&installed_x)
        .file(&installed_y)
        .folder("C:/Program Files/KiCad", &["9.0"])
        .mapped("KICAD9_3DMODEL_DIR", "/opt/kicad-libs/3dmodels");
    assert_eq!(
        computer.find("${KICAD9_3DMODEL_DIR}/P.3dshapes/X.wrl"),
        found(own)
    );
    // A model the folder does not have: the installed library's.
    assert_eq!(
        computer.find("${KICAD9_3DMODEL_DIR}/P.3dshapes/Y.step"),
        found(&installed_y)
    );
    // The settings' value of a library variable is tried before the
    // installed library too.
    let computer = Computer::default()
        .file(own)
        .file(&installed_x)
        .folder("C:/Program Files/KiCad", &["9.0"])
        .setting("KISYS3DMOD", "/opt/kicad-libs/3dmodels");
    assert_eq!(computer.find("${KISYS3DMOD}/P.3dshapes/X.step"), found(own));
}

#[test]
fn a_value_naming_other_variables_takes_theirs() {
    let computer = Computer::default()
        .file("/boards/demo/lib/3d/A.step")
        .file("/home/u/kicad/3p/3dmodels/B.step")
        .env("HOME", "/home/u")
        .setting("PROJECT_3D", "${KIPRJMOD}/lib/3d")
        .setting("KICAD9_3RD_PARTY", "${HOME}/kicad/3p")
        .setting("LOOP", "${LOOP}/x")
        .setting("NEEDS", "${NOT_SET}/x");
    assert_eq!(
        computer.find("${PROJECT_3D}/A.step"),
        found("/boards/demo/lib/3d/A.step")
    );
    assert_eq!(
        computer.find("${KICAD9_3RD_PARTY}/3dmodels/B.step"),
        found("/home/u/kicad/3p/3dmodels/B.step")
    );
    // A value naming itself, or a variable that is not set, is no value.
    assert_eq!(
        computer.find("${LOOP}/A.step"),
        ModelFile::Unset("LOOP".to_owned())
    );
    assert_eq!(
        computer.find("${NEEDS}/A.step"),
        ModelFile::Unset("NOT_SET".to_owned())
    );
}

#[test]
fn the_third_party_folder_is_found_where_the_add_on_manager_installs_it() {
    let linux = "/home/u/.local/share/kicad/9.0/3rdparty/3dmodels/com_vendor/X.step";
    let computer = Computer::default().file(linux).env("HOME", "/home/u");
    assert_eq!(
        computer.find("${KICAD9_3RD_PARTY}/3dmodels/com_vendor/X.wrl"),
        found(linux)
    );
    // The unversioned name and an older version's find the newest found.
    let newer = "/home/u/.local/share/kicad/10.0/3rdparty/3dmodels/com_vendor/X.step";
    let computer = Computer::default()
        .file(linux)
        .file(newer)
        .env("HOME", "/home/u")
        .folder("/home/u/.local/share/kicad", &["9.0", "10.0", "template"]);
    assert_eq!(
        computer.find("${KICAD_3RD_PARTY}/3dmodels/com_vendor/X.step"),
        found(newer)
    );
    assert_eq!(
        computer.find("${KICAD8_3RD_PARTY}/3dmodels/com_vendor/X.step"),
        found(newer)
    );
    // Its own version first when it is there.
    assert_eq!(
        computer.find("${KICAD9_3RD_PARTY}/3dmodels/com_vendor/X.step"),
        found(linux)
    );
    // On Windows and macOS, in the documents folder.
    let windows = "C:/Users/u/Documents/KiCad/9.0/3rdparty/3dmodels/com_vendor/X.step";
    let computer = Computer::default()
        .file(windows)
        .env("USERPROFILE", "C:/Users/u");
    assert_eq!(
        computer.find("${KICAD9_3RD_PARTY}/3dmodels/com_vendor/X.step"),
        found(windows)
    );
}

#[test]
fn the_settings_variables_are_read_from_the_environment_section() {
    let text = r#"{
  "api": {"enable_server": false},
  "environment": {
    "show_warning_dialog": false,
    "vars": {
      "ANT3DMDL": "C:\\Users\\u\\Documents\\antenna\\3d",
      "KICAD9_3RD_PARTY": "${HOME}/kicad/3p",
      "BLANK": " ",
      "NUMBER": 3,
      "NOTHING": null
    }
  }
}"#;
    assert_eq!(
        settings_variables(text),
        vec![
            (
                "ANT3DMDL".to_owned(),
                "C:\\Users\\u\\Documents\\antenna\\3d".to_owned()
            ),
            ("KICAD9_3RD_PARTY".to_owned(), "${HOME}/kicad/3p".to_owned()),
        ]
    );
    // No variables, other settings and damaged text give none.
    assert!(settings_variables(r#"{"environment": {"vars": null}}"#).is_empty());
    assert!(settings_variables(r#"{"appearance": {}}"#).is_empty());
    assert!(settings_variables("{\"environment\": ").is_empty());
    assert!(settings_variables("").is_empty());
}

#[test]
fn the_newest_settings_give_a_value_and_a_file_that_cannot_be_read_is_passed_over() {
    let env = |name: &str| match name {
        "HOME" => Some("/home/u".to_owned()),
        "APPDATA" => Some("C:/Users/u/AppData/Roaming".to_owned()),
        _ => None,
    };
    let subfolders = |p: &Path| -> Vec<String> {
        if p == Path::new("/home/u/.config/kicad") {
            vec!["8.0".into(), "9.0".into(), "colors".into()]
        } else if p == Path::new("C:/Users/u/AppData/Roaming/kicad") {
            vec!["9.0".into()]
        } else {
            Vec::new()
        }
    };
    assert_eq!(
        editor_settings_files(&env, &subfolders),
        [
            "/home/u/.config/kicad/9.0/kicad_common.json",
            "C:/Users/u/AppData/Roaming/kicad/9.0/kicad_common.json",
            "/home/u/.config/kicad/8.0/kicad_common.json",
        ]
        .map(PathBuf::from)
    );
    let vars = |pairs: &str| format!(r#"{{"environment": {{"vars": {{{pairs}}}}}}}"#);
    let linux9 = vars(r#""A": "/new/a", "B": "/new/b""#);
    let windows9 = vars(r#""A": "C:/a", "C": "C:/c""#);
    let linux8 = vars(r#""A": "/old/a", "D": "/old/d""#);
    // The settings files are joined with the platform's separator (a
    // backslash on Windows): compare them with forward slashes.
    let slashed = |p: &Path| p.to_str().map(|s| s.replace('\\', "/"));
    let read = |p: &Path| -> Option<String> {
        match slashed(p)?.as_str() {
            "/home/u/.config/kicad/9.0/kicad_common.json" => Some(linux9.clone()),
            "C:/Users/u/AppData/Roaming/kicad/9.0/kicad_common.json" => Some(windows9.clone()),
            "/home/u/.config/kicad/8.0/kicad_common.json" => Some(linux8.clone()),
            _ => None,
        }
    };
    let got = editor_variables(&env, &subfolders, &read);
    let want: BTreeMap<String, String> = [("A", "/new/a"), ("B", "/new/b"), ("C", "C:/c")]
        .into_iter()
        .chain([("D", "/old/d")])
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    assert_eq!(got, want);
    // The newest file missing or damaged: the others still give theirs.
    let damaged = |p: &Path| -> Option<String> {
        match slashed(p)?.as_str() {
            "/home/u/.config/kicad/9.0/kicad_common.json" => Some("{\"environment\"".to_owned()),
            "/home/u/.config/kicad/8.0/kicad_common.json" => Some(linux8.clone()),
            _ => None,
        }
    };
    let got = editor_variables(&env, &subfolders, &damaged);
    assert_eq!(got.get("A").map(String::as_str), Some("/old/a"));
    assert_eq!(got.len(), 2);
    // No settings anywhere: none.
    assert!(editor_variables(&env, &subfolders, &|_| None).is_empty());
}

#[test]
fn the_editor_s_own_settings_folder_comes_first() {
    let env = |name: &str| match name {
        "KICAD_CONFIG_HOME" => Some("/portable/settings".to_owned()),
        "XDG_CONFIG_HOME" => Some("/home/u/cfg".to_owned()),
        "HOME" => Some("/home/u".to_owned()),
        _ => None,
    };
    let subfolders = |p: &Path| -> Vec<String> {
        if p == Path::new("/portable/settings") || p == Path::new("/home/u/cfg/kicad") {
            vec!["9.0".into()]
        } else {
            Vec::new()
        }
    };
    assert_eq!(
        editor_settings_files(&env, &subfolders),
        [
            "/portable/settings/9.0/kicad_common.json",
            "/home/u/cfg/kicad/9.0/kicad_common.json",
        ]
        .map(PathBuf::from)
    );
}
