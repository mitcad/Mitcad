// SPDX-License-Identifier: MIT
//! Where a footprint's 3D model is: its path with the variables it uses
//! (`${KIPRJMOD}`, the 3D library's variables, any other from the
//! environment) put in, relative to the board's folder when it is
//! relative, and a STEP file beside a VRML one taken instead of it.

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

/// The folders the 3D library is installed in on the usual systems, for a
/// library variable that is not set; `home` the user's home folder.
fn library_folders(version: Option<u32>, home: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = [
        "/usr/share/kicad/3dmodels",
        "/usr/local/share/kicad/3dmodels",
        "/usr/share/kicad/modules/packages3d",
        "/var/lib/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad/3dmodels",
        "/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(home) = home {
        out.push(Path::new(home).join(
            ".local/share/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad/3dmodels",
        ));
    }
    let versions: Vec<u32> = match version {
        Some(v) => vec![v],
        None => vec![9, 8, 7, 6],
    };
    for v in versions {
        out.push(PathBuf::from(format!(
            "C:/Program Files/KiCad/{v}.0/share/kicad/3dmodels"
        )));
    }
    out.push(PathBuf::from(
        "C:/Program Files/KiCad/share/kicad/modules/packages3d",
    ));
    out
}

/// The path's text with each `${NAME}` or `$(NAME)` given by `value`:
/// every way to put the variables in (a library variable that is not set
/// has several folders). Err: the name of a variable without a value.
fn expansions(path: &str, value: &dyn Fn(&str) -> Vec<String>) -> Result<Vec<String>, String> {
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
        let values = value(name);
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

/// Where a model's `path` leads, read from a board in `board_dir`:
/// `env` gives the environment's variables, `exists` whether a file is
/// there.
pub fn find_model(
    path: &str,
    board_dir: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> ModelFile {
    let home = env("HOME").or_else(|| env("USERPROFILE"));
    let value = |name: &str| -> Vec<String> {
        if name == "KIPRJMOD" {
            return vec![board_dir.to_string_lossy().into_owned()];
        }
        if let Some(v) = env(name).filter(|v| !v.trim().is_empty()) {
            return vec![v];
        }
        match library_variable(name) {
            Some(version) => library_folders(version, home.as_deref())
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            None => Vec::new(),
        }
    };
    let candidates = match expansions(path, &value) {
        Ok(c) => c,
        Err(name) => return ModelFile::Unset(name),
    };
    let mut vrml = None;
    let mut other = None;
    for text in candidates {
        let p = PathBuf::from(text.replace('\\', "/"));
        let p = if p.is_relative() {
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
