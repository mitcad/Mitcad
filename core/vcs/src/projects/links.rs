// SPDX-License-Identifier: MIT
//! Preserve component source identities when project files move (mitcad#168),
//! and repair the links to a file that was moved outside MitCad
//! (mitcad#7826). Work on file JSON so B-rep references and unknown optional
//! fields survive.

use std::borrow::Cow;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use mitcad_model::file::{brep_references, linked_paths};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use crate::remote::{ErrorClass, RemoteError};
use crate::{ProjectRepo, VcsError, absolute, io_error, is_design_file};

pub(super) struct LinkRewrite {
    pub before: String,
    pub after: String,
    pub bytes: Vec<u8>,
    /// The files its changed links name now.
    pub targets: Vec<PathBuf>,
}

/// Why the project's component links change.
pub(super) enum LinkWork {
    /// A design or folder is moved in the project.
    Move { from: PathBuf, to: PathBuf },
    /// Files that are not where the links say have been found: each link's
    /// file, as [`physical_path`] gives it, and the file found.
    Repair {
        links: Vec<(PathBuf, PathBuf)>,
        /// Designs left as they are: the open one, whose links the model
        /// repairs.
        skip: Vec<PathBuf>,
    },
}

impl LinkWork {
    fn skips(&self, design: &Path) -> bool {
        match self {
            Self::Move { .. } => false,
            Self::Repair { skip, .. } => skip.iter().any(|s| crate::same_folder(s, design)),
        }
    }

    /// Where the design at `path` is afterwards.
    fn destination(&self, path: &Path) -> PathBuf {
        match self {
            Self::Move { from, to } => moved_path(path, from, to),
            Self::Repair { .. } => None,
        }
        .unwrap_or_else(|| path.to_path_buf())
    }

    /// The file that a link to `file` names afterwards; None: the same.
    fn target(&self, file: &Path) -> Result<Option<PathBuf>, VcsError> {
        Ok(match self {
            Self::Move { from, to } => moved_path(file, from, to),
            Self::Repair { links, .. } => {
                let file = physical_path(file)?;
                links
                    .iter()
                    .find(|(from, _)| *from == file)
                    .map(|(_, to)| to.clone())
            }
        })
    }

    fn unsaved(&self, design: &str) -> String {
        match self {
            Self::Move { .. } => format!(
                "{design} has unsaved changes; save it before moving project files so its component links can be checked"
            ),
            Self::Repair { .. } => format!(
                "{design} has unsaved changes; save it before the project's links are repaired so its component links can be checked"
            ),
        }
    }

    fn unreadable(&self, design: &str, error: &str) -> String {
        match self {
            Self::Move { .. } => format!(
                "cannot check component links in {design}: {error}; repair this design before moving project files"
            ),
            Self::Repair { .. } => format!(
                "cannot check component links in {design}: {error}; repair this design before the project's links are repaired"
            ),
        }
    }

    fn open(&self, design: &str) -> String {
        match self {
            Self::Move { .. } => format!(
                "{design} is open and its component links must change; close this design before moving the source, then reopen it"
            ),
            Self::Repair { .. } => format!(
                "{design} is open and its component links must change; close this design before the project's links are repaired, then reopen it"
            ),
        }
    }
}

fn refusal(message: impl Into<String>) -> VcsError {
    VcsError::Remote(RemoteError::new(ErrorClass::LocalChanges, message))
}

/// Resolve an existing ancestor too: a modified document's file may
/// already be missing, while its project folder is opened through an alias.
pub(super) fn physical_path(path: &Path) -> Result<PathBuf, VcsError> {
    let path = absolute(path)?;
    for ancestor in path.ancestors() {
        if let Ok(canonical) = fs::canonicalize(ancestor) {
            let rest = path.strip_prefix(ancestor).expect("ancestor");
            // All of it is there: joining an empty rest would end the path
            // with `/`, and a file so named is not found.
            return Ok(if rest.as_os_str().is_empty() {
                canonical
            } else {
                canonical.join(rest)
            });
        }
    }
    Ok(path)
}

/// Lexical first (also works for a missing source); canonical paths also
/// recognise existing sources spelled with different case or an alias.
fn moved_path(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    // The file itself: joining an empty rest would end its path with `/`.
    let below = |tail: &Path| {
        if tail.as_os_str().is_empty() {
            to.to_path_buf()
        } else {
            to.join(tail)
        }
    };
    if let Ok(tail) = path.strip_prefix(from) {
        return Some(below(tail));
    }
    let (Ok(path), Ok(from)) = (fs::canonicalize(path), fs::canonicalize(from)) else {
        return None;
    };
    path.strip_prefix(from).ok().map(below)
}

fn relative_path(target: &Path, directory: &Path) -> PathBuf {
    let target: Vec<_> = target.components().collect();
    let directory: Vec<_> = directory.components().collect();
    let shared = target
        .iter()
        .zip(&directory)
        .take_while(|(a, b)| a == b)
        .count();
    // Different Windows drives: retain an absolute path.
    if shared == 0 {
        return target.iter().collect();
    }
    let mut out = PathBuf::new();
    for _ in &directory[shared..] {
        out.push("..");
    }
    for part in &target[shared..] {
        out.push(part);
    }
    out
}

fn path_text(path: &Path) -> Result<String, VcsError> {
    path.to_str()
        .map(|text| text.replace(std::path::MAIN_SEPARATOR, "/"))
        .ok_or_else(|| refusal(format!("{} is not a Unicode link path", path.display())))
}

/// Enumerate every visible working design, including unversioned ones.
/// An incomplete scan cannot establish that a move preserves its links.
fn designs_in(root: &Path) -> Result<Vec<PathBuf>, VcsError> {
    let mut designs = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).map_err(|e| io_error("read", &folder, e))? {
            let entry = entry.map_err(|e| io_error("read", &folder, e))?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| io_error("read", &path, e))?;
            if kind.is_symlink() {
                return Err(refusal(format!(
                    "cannot check component links through {}; move or remove this link first",
                    path.display()
                )));
            }
            if kind.is_dir() {
                folders.push(path);
            } else if is_design_file(&path.to_string_lossy()) {
                if !kind.is_file() {
                    return Err(refusal(format!(
                        "{} is not a regular design file",
                        path.display()
                    )));
                }
                designs.push(path);
            }
        }
    }
    designs.sort();
    Ok(designs)
}

/// What a change of component links needs of a design file. The rest, B-rep
/// text of megabytes in many designs, is passed over without being built
/// (mitcad#8188): a move reads every design of the project.
#[derive(Deserialize)]
struct Linking<'a> {
    format: Option<Value>,
    version: Option<Value>,
    #[serde(borrow, default)]
    components: Vec<LinkingComponent<'a>>,
}

#[derive(Deserialize)]
struct LinkingComponent<'a> {
    library: Option<IgnoredAny>,
    #[serde(borrow)]
    link: Option<LinkingSource<'a>>,
}

#[derive(Deserialize)]
struct LinkingSource<'a> {
    #[serde(borrow)]
    path: Cow<'a, str>,
}

/// The files that links name afterwards ([`LinkWork::target`]), each asked
/// of the file system once: designs link the same files many times.
#[derive(Default)]
struct Targets(BTreeMap<PathBuf, Option<PathBuf>>);

impl Targets {
    fn of(&mut self, work: &LinkWork, file: &Path) -> Result<Option<PathBuf>, VcsError> {
        if let Some(known) = self.0.get(file) {
            return Ok(known.clone());
        }
        let target = work.target(file)?;
        self.0.insert(file.to_path_buf(), target.clone());
        Ok(target)
    }
}

/// Whether a link of the design `text` in `parent` may change; `moves`: the
/// design itself goes to another folder. The links are compared as the
/// rewrite compares them, so an alias or another spelling of the source
/// counts. Also true for a file that is not plainly a design of this build:
/// the whole read then says what is wrong with it.
fn may_change(
    work: &LinkWork,
    targets: &mut Targets,
    text: &str,
    parent: &Path,
    moves: bool,
) -> Result<bool, VcsError> {
    let Ok(design) = serde_json::from_str::<Linking>(text.trim_start_matches('\u{feff}')) else {
        return Ok(true);
    };
    let header = json!({"format": design.format, "version": design.version});
    if brep_references(&header.to_string()).is_err() {
        return Ok(true);
    }
    for component in &design.components {
        // Library links resolve through their library's identity.
        let (None, Some(link)) = (&component.library, &component.link) else {
            continue;
        };
        let source = Path::new(link.path.as_ref());
        if (moves && source.is_relative())
            || targets
                .of(work, &absolute(&parent.join(source))?)?
                .is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

impl ProjectRepo {
    /// Prepare all link edits before any filesystem mutation. Open owners
    /// are refused: their undo states or unsaved commands could put an old
    /// path back on disk. The application supplies every window's paths.
    pub(super) fn link_rewrites(
        &self,
        work: &LinkWork,
        command: &Value,
    ) -> Result<Vec<LinkRewrite>, VcsError> {
        let root = self.root();
        let physical_root = physical_path(root)?;
        for path in command
            .get("modified_designs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(path) = path.as_str()
                && !work.skips(Path::new(path))
                && physical_path(Path::new(path))?.starts_with(&physical_root)
            {
                return Err(refusal(work.unsaved(path)));
            }
        }
        let mut rewrites = Vec::new();
        let mut known = Targets::default();
        for path in designs_in(root)? {
            if work.skips(&path) {
                continue;
            }
            let before = self.relative(&path)?;
            let destination = work.destination(&path);
            let parent = path.parent().expect("design inside project");
            let next_parent = destination.parent().expect("destination inside project");
            let text = fs::read_to_string(&path).map_err(|e| io_error("read", &path, e))?;
            if !may_change(work, &mut known, &text, parent, parent != next_parent)? {
                continue;
            }
            #[cfg(test)]
            self.whole_reads.set(self.whole_reads.get() + 1);
            brep_references(&text)
                .map_err(|e| refusal(work.unreadable(&before, &e.to_string())))?;
            let mut design: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
                .map_err(|e| refusal(format!("cannot read {before}: {e}")))?;
            let mut changed = false;
            let mut targets = Vec::new();
            if let Some(components) = design.get_mut("components") {
                let components = components
                    .as_array_mut()
                    .ok_or_else(|| refusal(format!("{before}: components is not an array")))?;
                for component in components {
                    // Library links resolve through their library's identity.
                    if component
                        .get("library")
                        .is_some_and(|library| !library.is_null())
                    {
                        continue;
                    }
                    let Some(link) = component.get_mut("link").filter(|link| !link.is_null())
                    else {
                        continue;
                    };
                    let given = link.get("path").and_then(Value::as_str).ok_or_else(|| {
                        refusal(format!("{before}: a component has no source path"))
                    })?;
                    let source = Path::new(given);
                    let resolved = absolute(&parent.join(source))?;
                    let mapped = known.of(work, &resolved)?;
                    if mapped.is_none() && (source.is_absolute() || parent == next_parent) {
                        continue;
                    }
                    let given_file = mapped.clone();
                    let target = mapped.unwrap_or(resolved);
                    let new_path = if source.is_relative() {
                        relative_path(&target, next_parent)
                    } else {
                        target
                    };
                    let new_path = path_text(&new_path)?;
                    if new_path != given {
                        link["path"] = Value::String(new_path);
                        targets.extend(given_file);
                        changed = true;
                    }
                }
            }
            if !changed {
                continue;
            }
            let open = command
                .get("open_designs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|open| crate::same_folder(Path::new(open), &path));
            if open {
                return Err(refusal(work.open(&before)));
            }
            let mut bytes =
                serde_json::to_vec_pretty(&design).map_err(|e| VcsError::File(e.to_string()))?;
            bytes.push(b'\n');
            rewrites.push(LinkRewrite {
                before,
                after: self.relative(&destination)?,
                bytes,
                targets,
            });
        }
        Ok(rewrites)
    }

    /// A design that a repair would make a component of itself, and the file
    /// its link gets that leads back to it: each design is followed from the
    /// files its own links get only, along the links as they are after the
    /// repair.
    pub(super) fn design_in_itself<'a>(
        &self,
        work: &LinkWork,
        rewrites: &'a [LinkRewrite],
    ) -> Result<Option<(&'a str, &'a Path)>, VcsError> {
        let root = physical_path(self.root())?;
        // Each file is read once.
        let mut links: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for rewrite in rewrites {
            let design = physical_path(&self.root().join(&rewrite.before))?;
            for target in &rewrite.targets {
                let mut seen = BTreeSet::new();
                let mut queue = vec![physical_path(target)?];
                while let Some(file) = queue.pop() {
                    if file == design {
                        return Ok(Some((rewrite.before.as_str(), target.as_path())));
                    }
                    if !seen.insert(file.clone()) {
                        continue;
                    }
                    let next = match links.entry(file) {
                        Entry::Occupied(known) => known.into_mut(),
                        Entry::Vacant(new) => {
                            let read = links_after(work, &root, new.key())?;
                            new.insert(read)
                        }
                    };
                    queue.extend(next.iter().cloned());
                }
            }
        }
        Ok(None)
    }
}

/// The files that the design `file` links once the work is done, as
/// [`physical_path`] gives them. A design of `skip` counts as repaired too:
/// the model repairs its links. Only designs below `root` are repaired; a
/// file that is not there or cannot be read links nothing.
fn links_after(work: &LinkWork, root: &Path, file: &Path) -> Result<Vec<PathBuf>, VcsError> {
    let Ok(text) = fs::read_to_string(file) else {
        return Ok(Vec::new());
    };
    let folder = file.parent().unwrap_or(Path::new(""));
    let mut files = Vec::new();
    for path in linked_paths(&text) {
        let linked = absolute(&folder.join(path))?;
        let mapped = if file.starts_with(root) {
            work.target(&linked)?
        } else {
            None
        };
        files.push(physical_path(&mapped.unwrap_or(linked))?);
    }
    Ok(files)
}
