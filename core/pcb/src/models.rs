// SPDX-License-Identifier: MIT
//! Where a footprint's 3D model is: its path with the variables it uses
//! put in (`${KIPRJMOD}`; the environment's; MitCad's own folders for
//! variables; the board editor's common settings; the folders the 3D
//! library and the third-party libraries are installed in, mitcad#3110),
//! relative to the board's folder when it is relative, and a STEP file
//! beside a VRML one taken instead of it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What a model's path leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelFile {
    /// A STEP or IGES file, which the import reads.
    Found(PathBuf),
    /// Only a VRML file (no STEP file beside it): a mesh for display
    /// without solids, not read.
    Vrml(PathBuf),
    /// A file of a kind the import does not read.
    Unsupported(PathBuf),
    /// No file where the path leads.
    Missing,
    /// A variable the path uses is not set (its name).
    Unset(String),
}

/// The values the variables of a models' paths take besides the board's
/// folder and the environment's (mitcad#3110): MitCad's own folders for
/// variables (Preferences), then the board editor's common settings
/// ([`crate::editor_variables`]). Each holds names and their values; a
/// blank value counts as none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathVariables {
    /// MitCad's folders for variables, the user's setting: before the
    /// editor's settings.
    pub mapped: BTreeMap<String, String>,
    /// The board editor's common settings' variables.
    pub settings: BTreeMap<String, String>,
}

/// Where [`find_model_in`] looks: the environment's variables, the other
/// values of variables, whether a file is there and the names of a
/// folder's subfolders ([`subfolders`]; the installed libraries are found
/// by them).
#[derive(Clone, Copy)]
pub struct ModelSearch<'a> {
    pub env: &'a dyn Fn(&str) -> Option<String>,
    pub variables: &'a PathVariables,
    pub exists: &'a dyn Fn(&Path) -> bool,
    pub subfolders: &'a dyn Fn(&Path) -> Vec<String>,
}

/// The file kinds read as solids.
fn readable(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "step" | "stp" | "iges" | "igs"
        )
    })
}

fn is_vrml(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "wrl" | "wrz" | "vrml"))
}

/// Whether a variable is one of the 3D library's (`KICAD8_3DMODEL_DIR`,
/// `KISYS3DMOD`), and the program version it names (8), if any.
fn library_variable(name: &str) -> Option<Option<u32>> {
    if name == "KISYS3DMOD" || name == "KICAD_3DMODEL_DIR" {
        return Some(None);
    }
    let digits = name.strip_prefix("KICAD")?.strip_suffix("_3DMODEL_DIR")?;
    if digits.is_empty() {
        return Some(None);
    }
    digits.parse::<u32>().ok().map(Some)
}

/// Whether a variable is the folder of the third-party libraries
/// (`KICAD9_3RD_PARTY`, `KICAD_3RD_PARTY`), and the program version it
/// names (9), if any.
fn third_party_variable(name: &str) -> Option<Option<u32>> {
    let digits = name.strip_prefix("KICAD")?.strip_suffix("_3RD_PARTY")?;
    if digits.is_empty() {
        return Some(None);
    }
    digits.parse::<u32>().ok().map(Some)
}

/// The folder the board design program installs its versions in on
/// Windows, one folder for each (`10.0`, `9.0`).
const WINDOWS_INSTALLS: &str = "C:/Program Files/KiCad";

/// The 3D library's folder in a Windows installation's folder.
const WINDOWS_LIBRARY: &str = "share/kicad/3dmodels";

/// The version a folder is named by (`10.0`, `9.0`, `11`, `9.99`): its
/// major and minor numbers; none for another folder.
pub(crate) fn install_version(name: &str) -> Option<(u32, u32)> {
    let (major, minor) = match name.split_once('.') {
        Some((major, minor)) => (major, minor),
        None => (name, "0"),
    };
    let number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    Some((number(major)?, number(minor)?))
}

/// The subfolders of `folder` named by a version (from `subfolders`), the
/// newest first: every version there, also one newer than this code knows.
pub(crate) fn version_folders(
    folder: &Path,
    subfolders: &dyn Fn(&Path) -> Vec<String>,
) -> Vec<String> {
    let mut found: Vec<((u32, u32), String)> = subfolders(folder)
        .into_iter()
        .filter_map(|name| install_version(&name).map(|v| (v, name)))
        .collect();
    // Newest first; the same version twice (`10` and `10.0`) by name.
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, name)| name).collect()
}

/// Each path once, in its first place.
fn each_once(paths: &mut Vec<PathBuf>) {
    let mut seen = Vec::with_capacity(paths.len());
    paths.retain(|p| {
        let new = !seen.contains(p);
        if new {
            seen.push(p.clone());
        }
        new
    });
}

/// The folders the 3D library is installed in on the usual systems, for a
/// library variable that has no value, in the order they are tried: the
/// installation of the version the variable names first (on Windows,
/// `KICAD8_3DMODEL_DIR` the one of 8.0), then the usual Linux and macOS
/// folders, then every Windows installation found, the newest first (the
/// program resolves an older variable to its current library itself), then
/// the oldest programs' folder. `home` is the user's home folder,
/// `subfolders` the names of a folder's subfolders.
fn library_folders(
    version: Option<u32>,
    home: Option<&str>,
    subfolders: &dyn Fn(&Path) -> Vec<String>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(v) = version {
        out.push(PathBuf::from(format!(
            "{WINDOWS_INSTALLS}/{v}.0/{WINDOWS_LIBRARY}"
        )));
    }
    out.extend(
        [
            "/usr/share/kicad/3dmodels",
            "/usr/local/share/kicad/3dmodels",
            "/usr/share/kicad/modules/packages3d",
            "/var/lib/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad/3dmodels",
            "/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels",
        ]
        .iter()
        .map(PathBuf::from),
    );
    if let Some(home) = home {
        out.push(Path::new(home).join(
            ".local/share/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad/3dmodels",
        ));
    }
    for install in version_folders(Path::new(WINDOWS_INSTALLS), subfolders) {
        out.push(PathBuf::from(format!(
            "{WINDOWS_INSTALLS}/{install}/{WINDOWS_LIBRARY}"
        )));
    }
    out.push(PathBuf::from(format!(
        "{WINDOWS_INSTALLS}/share/kicad/modules/packages3d"
    )));
    // Each folder once (the named version's installation is found too).
    each_once(&mut out);
    out
}

/// The folders the program's add-on manager installs third-party
/// libraries in by default, for a third-party variable that has no value
/// (mitcad#3110): in each of the user's data folders of the program (the
/// Linux one, `$XDG_DATA_HOME/kicad` or `~/.local/share/kicad`, the
/// Flatpak one, and `~/Documents/KiCad` on Windows and macOS), the
/// `3rdparty` folder of the version the variable names first, then of
/// every version found there, the newest first.
fn third_party_folders(
    version: Option<u32>,
    env: &dyn Fn(&str) -> Option<String>,
    home: Option<&str>,
    subfolders: &dyn Fn(&Path) -> Vec<String>,
) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Some(data) = env("XDG_DATA_HOME").filter(|v| !v.trim().is_empty()) {
        bases.push(Path::new(&data).join("kicad"));
    }
    if let Some(home) = home {
        let home = Path::new(home);
        bases.push(home.join(".local/share/kicad"));
        bases.push(home.join(".var/app/org.kicad.KiCad/data/kicad"));
        bases.push(home.join("Documents/KiCad"));
    }
    let mut out = Vec::new();
    for base in &bases {
        if let Some(v) = version {
            out.push(base.join(format!("{v}.0")).join("3rdparty"));
        }
        for found in version_folders(base, subfolders) {
            out.push(base.join(found).join("3rdparty"));
        }
    }
    each_once(&mut out);
    out
}

/// Whether a path's text begins with a Windows drive (`C:/`, `C:\`): a
/// whole path, also where the system running this does not have drives.
fn has_drive(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\')
}

/// The names of a folder's subfolders (none when it cannot be read), for
/// [`find_model`]'s search of the installed 3D libraries.
pub fn subfolders(path: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect()
}

/// The path's text with each `${NAME}` or `$(NAME)` given by `value`:
/// every way to put the variables in (a variable may have several
/// folders). Err: the name of a variable without a value.
fn expansions(
    path: &str,
    value: &dyn Fn(&str) -> Result<Vec<String>, String>,
) -> Result<Vec<String>, String> {
    let mut outs = vec![String::new()];
    let mut rest = path;
    while let Some(i) = rest.find('$') {
        let after = &rest[i + 1..];
        let close = match after.chars().next() {
            Some('{') => '}',
            Some('(') => ')',
            _ => {
                for o in &mut outs {
                    o.push_str(&rest[..=i]);
                }
                rest = after;
                continue;
            }
        };
        let Some(end) = after.find(close) else {
            break;
        };
        let name = &after[1..end];
        let values = value(name)?;
        if values.is_empty() {
            return Err(name.to_owned());
        }
        let mut next = Vec::with_capacity(outs.len() * values.len());
        for o in &outs {
            for v in &values {
                next.push(format!("{o}{}{v}", &rest[..i]));
            }
        }
        outs = next;
        rest = &after[end + 1..];
    }
    for o in &mut outs {
        o.push_str(rest);
    }
    Ok(outs)
}

/// How many variables deep a variable's value may name another (`A` set to
/// `${B}/models`): deeper, or a value naming itself, counts as not set.
const NESTING: usize = 8;

/// The values of a model path's variables for a board in `board_dir`.
struct Values<'a> {
    board_dir: String,
    search: &'a ModelSearch<'a>,
    home: Option<String>,
}

impl Values<'_> {
    /// The values `name` takes, in the order they are tried:
    /// - `KIPRJMOD`: the board's folder;
    /// - set in the environment (not blank): that value alone, as the
    ///   board editor takes it over its own settings;
    /// - else MitCad's folder for it, then the editor's settings' value,
    ///   then, for a 3D library or third-party variable, the folders the
    ///   libraries are installed in.
    ///
    /// A value naming other variables takes theirs. Err: the name of a
    /// variable that has none.
    fn of(&self, name: &str, depth: usize) -> Result<Vec<String>, String> {
        if name == "KIPRJMOD" {
            return Ok(vec![self.board_dir.clone()]);
        }
        let given = |v: &str| !v.trim().is_empty();
        if let Some(v) = (self.search.env)(name).filter(|v| given(v)) {
            return self.expand(name, &v, depth);
        }
        let mut out = Vec::new();
        let mut inner_unset = None;
        let variables = self.search.variables;
        for v in [variables.mapped.get(name), variables.settings.get(name)]
            .into_iter()
            .flatten()
            .filter(|v| given(v))
        {
            match self.expand(name, v, depth) {
                Ok(values) => out.extend(values),
                Err(inner) => {
                    inner_unset.get_or_insert(inner);
                }
            }
        }
        let installed = if let Some(version) = library_variable(name) {
            library_folders(version, self.home.as_deref(), self.search.subfolders)
        } else if let Some(version) = third_party_variable(name) {
            third_party_folders(
                version,
                self.search.env,
                self.home.as_deref(),
                self.search.subfolders,
            )
        } else {
            Vec::new()
        };
        out.extend(installed.iter().map(|p| p.to_string_lossy().into_owned()));
        let mut seen: Vec<String> = Vec::with_capacity(out.len());
        out.retain(|v| {
            let new = !seen.contains(v);
            if new {
                seen.push(v.clone());
            }
            new
        });
        if out.is_empty() {
            return Err(inner_unset.unwrap_or_else(|| name.to_owned()));
        }
        Ok(out)
    }

    /// A value given for `name` with the variables it names put in.
    fn expand(&self, name: &str, value: &str, depth: usize) -> Result<Vec<String>, String> {
        if !value.contains("${") && !value.contains("$(") {
            return Ok(vec![value.to_owned()]);
        }
        if depth >= NESTING {
            return Err(name.to_owned());
        }
        expansions(value, &|inner| self.of(inner, depth + 1))
    }
}

/// Where a model's `path` leads, read from a board in `board_dir`:
/// `env` gives the environment's variables, `exists` whether a file is
/// there, `subfolders` the names of a folder's subfolders ([`subfolders`];
/// the installed libraries are found by them). No other values of
/// variables: [`find_model_in`] with empty [`PathVariables`].
pub fn find_model(
    path: &str,
    board_dir: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
    subfolders: &dyn Fn(&Path) -> Vec<String>,
) -> ModelFile {
    let variables = PathVariables::default();
    find_model_in(
        path,
        board_dir,
        &ModelSearch {
            env,
            variables: &variables,
            exists,
            subfolders,
        },
    )
}

/// Where a model's `path` leads, read from a board in `board_dir`, its
/// variables' values from `search` (see [`Values::of`] for their order):
/// the first readable file of every way to put them in, a STEP file
/// beside a VRML one taken for it.
pub fn find_model_in(path: &str, board_dir: &Path, search: &ModelSearch<'_>) -> ModelFile {
    let env = search.env;
    let exists = search.exists;
    let values = Values {
        board_dir: board_dir.to_string_lossy().into_owned(),
        search,
        home: env("HOME").or_else(|| env("USERPROFILE")),
    };
    let candidates = match expansions(path, &|name| values.of(name, 0)) {
        Ok(c) => c,
        Err(name) => return ModelFile::Unset(name),
    };
    let mut vrml = None;
    let mut other = None;
    for text in candidates {
        let p = PathBuf::from(text.replace('\\', "/"));
        let p = if p.is_relative() && !has_drive(&text) {
            board_dir.join(p)
        } else {
            p
        };
        if readable(&p) && exists(&p) {
            return ModelFile::Found(p);
        }
        // A STEP file beside a VRML one (the 3D library ships both).
        if is_vrml(&p) {
            for ext in ["step", "stp", "STEP", "STP"] {
                let step = p.with_extension(ext);
                if exists(&step) {
                    return ModelFile::Found(step);
                }
            }
            if exists(&p) {
                vrml.get_or_insert(p);
            }
        } else if exists(&p) {
            other.get_or_insert(p);
        }
    }
    match (vrml, other) {
        (Some(p), _) => ModelFile::Vrml(p),
        (None, Some(p)) => ModelFile::Unsupported(p),
        (None, None) => ModelFile::Missing,
    }
}
