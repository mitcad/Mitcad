// SPDX-License-Identifier: MIT
//! The folders an MCP server reads and writes files in: the headless
//! server's `--workspace`, or the live application's folders for designs
//! (mitcad#4404). Here, below the bridges, where its unit tests run
//! (mitcad#4488: `core/ffi` has no test binary, mitcad#4433); the servers
//! themselves are `core/ffi/src/mcp.rs`.

use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

/// The largest design, print source or preset snapshot an MCP call reads.
pub const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;

/// The folders a path of an MCP call must lie in.
pub struct Workspace {
    /// Where a relative path starts: the headless workspace, or the first
    /// folder for designs as the live application lists it.
    root: PathBuf,
    /// The folders a path must lie in, with their links resolved: the
    /// headless workspace alone, or the live application's folders for
    /// designs that exist (mitcad#4404).
    roots: Vec<PathBuf>,
    /// The live application's folders for designs as its refusals name
    /// them (`app/mcp/AgentFolders.cpp`); `None` headless.
    pub(crate) listed: Option<String>,
}

impl Workspace {
    /// The headless server's workspace: an existing folder.
    pub fn new(path: &str) -> Result<Self, String> {
        let root = fs::canonicalize(path).map_err(|e| format!("cannot open workspace: {e}"))?;
        path_text(&root)?;
        if !root.is_dir() {
            return Err("workspace must be an existing directory".to_owned());
        }
        Ok(Self {
            roots: vec![root.clone()],
            root,
            listed: None,
        })
    }

    /// The live application's folders for designs (mitcad#4404,
    /// `app/mcp/AgentFolders.cpp#agentFolders`) as a workspace, by the rules
    /// `document_open` reads with: a path is inside one when it is that
    /// folder or below it with its links resolved, `..` is refused and a
    /// relative path is relative to the first folder. The refusals are in
    /// the application's words.
    pub fn for_folders(folders: &[String]) -> Result<Self, String> {
        let Some(first) = folders.first() else {
            return Err(
                "No folder for designs is allowed: add one in Preferences › AI Assistants."
                    .to_owned(),
            );
        };
        // A folder that is not there now allows nothing, as in the
        // application.
        let roots = folders
            .iter()
            .filter_map(|folder| fs::canonicalize(folder).ok())
            .filter(|folder| folder.is_dir())
            .collect();
        let listed = folders
            .iter()
            .map(|folder| shown(Path::new(folder)))
            .collect::<Vec<_>>()
            .join(", ");
        Ok(Self {
            root: PathBuf::from(first),
            roots,
            listed: Some(listed),
        })
    }

    /// Where a relative path starts.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether `path` (links resolved) is a workspace folder or below one.
    pub fn contains(&self, path: &Path) -> bool {
        self.roots.iter().any(|root| path.starts_with(root))
    }

    /// The live refusal of `path` outside the folders for designs.
    fn outside(&self, path: &Path) -> String {
        format!(
            "{} is not in a folder for designs ({}).",
            shown(path),
            self.listed.as_deref().unwrap_or_default()
        )
    }

    pub(crate) fn candidate(&self, path: &str) -> Result<PathBuf, String> {
        let path = Path::new(if self.listed.is_some() {
            path.trim()
        } else {
            path
        });
        if path.as_os_str().is_empty()
            || path.components().any(|c| matches!(c, Component::ParentDir))
        {
            return Err(if self.listed.is_some() {
                "Paths must be nonempty and cannot contain '..'.".to_owned()
            } else {
                "paths must be nonempty and cannot contain '..'".to_owned()
            });
        }
        Ok(if path.is_absolute() {
            path.to_owned()
        } else {
            self.root.join(path)
        })
    }

    pub(crate) fn confined(&self, path: PathBuf) -> Result<PathBuf, String> {
        path_text(&path)?;
        if self.contains(&path) {
            Ok(path)
        } else if self.listed.is_some() {
            Err(self.outside(&path))
        } else {
            Err("path leaves the MCP workspace".to_owned())
        }
    }

    /// A file the live application's agent reads (mitcad#4404), checked in
    /// the order and words of `app/mcp/AgentFolders.cpp#agentPath`: its
    /// folder must exist and be in a folder for designs, then the file,
    /// a link followed, must exist there.
    fn live_read_path(&self, candidate: &Path) -> Result<PathBuf, String> {
        let parent = candidate.parent().unwrap_or(candidate);
        match fs::canonicalize(parent) {
            Ok(folder) if folder.is_dir() => {
                if !self.contains(&folder) {
                    return Err(self.outside(candidate));
                }
            }
            _ => return Err(format!("The folder {} does not exist.", shown(parent))),
        }
        let resolved = fs::canonicalize(candidate)
            .map_err(|_| format!("{} does not exist.", shown(candidate)))?;
        if !self.contains(&resolved) {
            return Err(self.outside(candidate));
        }
        if !resolved.is_file() {
            return Err(format!("{} is not a file.", shown(candidate)));
        }
        path_text(&resolved)?;
        Ok(resolved)
    }

    /// A file a call reads, with its links resolved, in the workspace.
    pub fn read_path(&self, path: &str) -> Result<PathBuf, String> {
        let path = self.candidate(path)?;
        if self.listed.is_some() {
            return self.live_read_path(&path);
        }
        let path = self.confined(
            fs::canonicalize(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?,
        )?;
        if !path.is_file() {
            return Err("input must be a regular file".to_owned());
        }
        Ok(path)
    }

    /// A file a call writes, in an existing folder of the workspace; an
    /// existing file only with `overwrite`.
    pub fn write_path(&self, path: &str, overwrite: bool) -> Result<PathBuf, String> {
        let candidate = self.candidate(path)?;
        let name = candidate
            .file_name()
            .ok_or_else(|| "output must have a file name".to_owned())?;
        let parent = candidate
            .parent()
            .ok_or_else(|| "output must have a parent directory".to_owned())?;
        let parent = self.confined(
            fs::canonicalize(parent).map_err(|e| format!("output directory must exist: {e}"))?,
        )?;
        if !parent.is_dir() {
            return Err("output parent must be a directory".to_owned());
        }
        let path = parent.join(name);
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                // Canonicalize even if overwrite is refused, so dangling
                // symlinks cannot be mistaken for absent output files.
                let resolved = self.confined(
                    fs::canonicalize(&path).map_err(|e| format!("cannot resolve output: {e}"))?,
                )?;
                if !resolved.is_file() {
                    return Err("output must be a regular file".to_owned());
                }
                if !overwrite {
                    return Err(
                        "output already exists; document_save requires overwrite: true".to_owned(),
                    );
                }
                Ok(resolved)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(path),
            Err(e) => Err(format!("cannot inspect output: {e}")),
        }
    }

    /// Whether a call may write `file` of a package (mitcad#6158: a URDF
    /// export's), whose folders the call makes when they are not there: the
    /// nearest folder above it that is there must be in the workspace with
    /// its links resolved, and so must an existing file, which needs
    /// `overwrite`; live, an existing file is never a link.
    pub fn check_package_file(&self, file: &Path, overwrite: bool) -> Result<(), String> {
        path_text(file)?;
        let mut nearest = None;
        for (above, folder) in file.ancestors().skip(1).enumerate() {
            match fs::symlink_metadata(folder) {
                // A link that leads nowhere is there too: resolving it fails.
                Ok(_) => {
                    nearest = Some((folder, above == 0));
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot inspect output: {e}")),
            }
        }
        let (folder, is_parent) =
            nearest.ok_or_else(|| "output directory must exist".to_owned())?;
        let inside = |path: &Path| -> Result<PathBuf, String> {
            let resolved =
                fs::canonicalize(path).map_err(|e| format!("cannot resolve output: {e}"))?;
            if self.contains(&resolved) {
                Ok(resolved)
            } else if self.listed.is_some() {
                Err(self.outside(file))
            } else {
                Err("path leaves the MCP workspace".to_owned())
            }
        };
        if !inside(folder)?.is_dir() {
            return Err("output parent must be a directory".to_owned());
        }
        if !is_parent {
            return Ok(());
        }
        let found = match fs::symlink_metadata(file) {
            Ok(found) => found,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("cannot inspect output: {e}")),
        };
        let regular = if self.listed.is_some() {
            found.is_file()
        } else {
            inside(file)?.is_file()
        };
        if !regular {
            return Err(format!("{} is not a regular file.", shown(file)));
        }
        if !overwrite {
            return Err(format!(
                "{} already exists: pass overwrite: true to replace it.",
                shown(file)
            ));
        }
        Ok(())
    }

    /// The project folder of a design file: the nearest folder above it,
    /// in the workspace, with the project marker.
    pub fn project_for(&self, file: &Path) -> Result<Option<PathBuf>, String> {
        let mut parent = file.parent();
        while let Some(directory) = parent {
            if !directory.starts_with(&self.root) {
                break;
            }
            let marker = directory.join(mitcad_model::file::PROJECT_MARKER);
            match fs::symlink_metadata(&marker) {
                Ok(_) => {
                    self.read_path(path_text(&marker)?)?;
                    return Ok(Some(directory.to_owned()));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot inspect project marker: {e}")),
            }
            if directory == self.root {
                break;
            }
            parent = directory.parent();
        }
        Ok(None)
    }
}

/// The bytes of `path`, refused when it is larger than `maximum`.
pub fn read_bounded(path: &Path, maximum: u64) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > maximum {
        return Err(io::Error::other(format!(
            "{} exceeds the MCP file size limit",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    file.take(maximum + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > maximum {
        return Err(io::Error::other("file exceeds the MCP file size limit"));
    }
    Ok(bytes)
}

/// A path as the live application's refusals show it: with the system's
/// separators, and without Windows' verbatim prefix of a resolved path.
pub fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text.to_owned()
    }
}

/// The path as text; MCP's paths are UTF-8.
pub fn path_text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "MCP paths must be valid UTF-8".to_owned())
}
