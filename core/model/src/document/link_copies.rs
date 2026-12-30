// SPDX-License-Identifier: MIT
//! Linked designs from outside the project (mitcad#1719).
//!
//! A link is followed only to a file in the design's project (mitcad#929;
//! for a design in no project, its folder). Before Insert Component links
//! a file, [`check_link`] says whether that link would be followed, and
//! [`copy_link_into_project`] copies a file that would not be into the
//! project's `parts/` folder, with the designs it links in turn that are
//! outside too, so that the copy is linked instead and followed when the
//! design opens again.
//!
//! A design copied into another project (Duplicate Design, Save Copy As)
//! brings its linked designs along the same way (mitcad#6383,
//! [`LinkedCopies::for_copy`]): both work out every copy first and write
//! nothing when one of them cannot be made.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use super::board_link::board_digest;
use super::components::{followed_link, link_root, normalized, relative_path, resolve_path};
use super::design_digest::digest_now;
use super::{DocState, ModelError, invalid};
use crate::assembly::ExternalLink;

/// The folder of the project (or of the design's folder, without a
/// project) that copies of linked files go into.
pub const LINK_COPY_FOLDER: &str = "parts";

/// Whether a link to a file would be followed when the design opens
/// again ([`check_link`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCheck {
    /// The file, absolute and without `.` and `..`.
    pub file: PathBuf,
    /// The link would be followed: the file is in the design's project.
    pub followed: bool,
    /// The folder a copy would go into ([`copy_link_into_project`]); None
    /// for a design without a folder (never saved).
    pub folder: Option<PathBuf>,
}

/// What [`copy_link_into_project`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCopy {
    /// The file to link: the copy of the file asked for (the file itself
    /// when it is in the project already).
    pub file: PathBuf,
    /// Every file copied, the one asked for first: (from, to).
    pub copied: Vec<(PathBuf, PathBuf)>,
}

/// Whether a link to `path` (absolute, or relative to `base`) from the
/// design whose folder is `base` would be followed when the design opens
/// again, and where a copy of the file would go.
pub fn check_link(path: &str, base: Option<&Path>) -> Result<LinkCheck, ModelError> {
    let file = absolute(path, base)?;
    let followed = followed_link(&file.to_string_lossy(), base).is_ok();
    let folder = base
        .and_then(link_root)
        .map(|root| root.join(LINK_COPY_FOLDER));
    Ok(LinkCheck {
        file,
        followed,
        folder,
    })
}

/// The design files from `path` (absolute, or relative to `base`) to the
/// design file `design` along their links (mitcad#2428): `[path]` when
/// `path` is `design` itself, `[path, a, design]` when `path` links `a`
/// and `a` links `design`, and so on; None when no chain of links leads
/// to `design`. Inserting such a file into `design` would make the design
/// a component of itself, so Insert Component and a design dropped from
/// the Projects panel refuse it. Every link is walked, also one that would
/// not be followed (outside the project): its file on disk still links
/// back. A file that is not there or cannot be read links nothing; a loop
/// of links that does not reach `design` ends.
pub fn link_back(
    path: &str,
    base: Option<&Path>,
    design: &Path,
) -> Result<Option<Vec<PathBuf>>, ModelError> {
    let start = absolute(path, base)?;
    let design = absolute(&design.to_string_lossy(), None)?;
    let real_design = std::fs::canonicalize(&design).ok();
    let is_design = |file: &Path| {
        file == design
            || real_design
                .as_ref()
                .is_some_and(|real| std::fs::canonicalize(file).is_ok_and(|f| &f == real))
    };
    if is_design(&start) {
        return Ok(Some(vec![start]));
    }
    // Breadth first, so that the chain said is the shortest; each file's
    // parent in it.
    let mut parents: BTreeMap<PathBuf, Option<PathBuf>> = BTreeMap::new();
    parents.insert(start.clone(), None);
    let mut queue = std::collections::VecDeque::from([start]);
    while let Some(file) = queue.pop_front() {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let from = file.parent().unwrap_or(Path::new("")).to_path_buf();
        for link in crate::file::linked_paths(&text) {
            let Ok(linked) = absolute(&link, Some(&from)) else {
                continue;
            };
            if parents.contains_key(&linked) {
                continue;
            }
            parents.insert(linked.clone(), Some(file.clone()));
            if is_design(&linked) {
                let mut chain = vec![linked];
                while let Some(Some(parent)) = chain.last().and_then(|last| parents.get(last)) {
                    chain.push(parent.clone());
                }
                chain.reverse();
                return Ok(Some(chain));
            }
            queue.push_back(linked);
        }
    }
    Ok(None)
}

/// Copies the design file `path` (absolute, or relative to `base`) into
/// the `parts/` folder of the project of the design whose folder is
/// `base` (without a project: of that folder), so that a link to the copy
/// is followed. A name taken there gets a suffix (`plate_2.mitcad`). The
/// designs the file links that are outside the project are copied there
/// too, and so on; the copies' links name the copies, and their links to
/// files in the project name those files from the copy's folder. A copy
/// is a single file: B-rep data it refers to in its own project's store
/// goes inside. Nothing is written over. A file in the project is not
/// copied: it is linked as it is.
pub fn copy_link_into_project(path: &str, base: &Path) -> Result<LinkCopy, ModelError> {
    let root = link_root(base).ok_or_else(|| {
        invalid("the design's folder cannot be read, so there is no project to copy into")
    })?;
    let source = absolute(path, Some(base))?;
    let mut copies = LinkedCopies::for_project(root);
    if copies.inside(&source) {
        return Ok(LinkCopy {
            file: source,
            copied: Vec::new(),
        });
    }
    copies.find(&source)?;
    copies.prepare()?;
    copies.write()?;
    Ok(LinkCopy {
        file: copies.copies[&source].clone(),
        copied: copies.order,
    })
}

/// The designs that a copy of the design file `source` at `target` would
/// bring along (mitcad#6383): those it links, with the designs they link in
/// turn, whose files are outside the project `target` is in. In the order
/// found; none for a copy in the same project (or folder without one),
/// whose links are followed as the original's are. Only reads.
pub fn designs_to_bring(source: &Path, target: &Path) -> Result<Vec<PathBuf>, ModelError> {
    let text = std::fs::read_to_string(source)
        .map_err(|e| invalid(format!("cannot read {}: {e}", label(source))))?;
    let links = crate::file::linked_paths(&text);
    let copies = LinkedCopies::for_copy(&links, source, target)?;
    Ok(copies.map(|c| c.sources()).unwrap_or_default())
}

/// The designs of the project the design file `design` is in (without one:
/// of its folder) that use it (mitcad#6695): a component links it, or a
/// drawing shows it by its file. Sorted, the design itself left out. When
/// it leaves the project, their links to it are not followed any more. Only
/// reads; hidden folders and links in the file system are passed over, and
/// a file that cannot be read uses nothing.
pub fn designs_linking(design: &Path) -> Result<Vec<PathBuf>, ModelError> {
    let design = absolute(&design.to_string_lossy(), None)?;
    let Some(root) = design.parent().and_then(link_root) else {
        return Ok(Vec::new());
    };
    let real_design = std::fs::canonicalize(&design).ok();
    let is_design = |file: &Path| {
        file == design
            || real_design
                .as_ref()
                .is_some_and(|real| std::fs::canonicalize(file).is_ok_and(|f| &f == real))
    };
    let mut linking = Vec::new();
    let mut folders = vec![root];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let file = entry.path();
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                folders.push(file);
                continue;
            }
            if !name.to_lowercase().ends_with(".mitcad") || is_design(&file) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            // A design without a link is not parsed ("link", "linked").
            if !text.contains("\"link") {
                continue;
            }
            let uses = crate::file::linked_paths(&text)
                .into_iter()
                .chain(crate::file::viewed_paths(&text))
                .any(|link| absolute(&link, Some(&folder)).is_ok_and(|linked| is_design(&linked)));
            if uses {
                linking.push(file);
            }
        }
    }
    linking.sort();
    Ok(linking)
}

/// A path made absolute and without `.` and `..`.
fn absolute(path: &str, base: Option<&Path>) -> Result<PathBuf, ModelError> {
    std::path::absolute(resolve_path(path, base))
        .map(|p| normalized(&p))
        .map_err(|e| invalid(format!("cannot resolve {path}: {e}")))
}

/// A file's name, for messages.
fn label(file: &Path) -> String {
    file.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("design")
        .to_owned()
}

/// Copies of designs in a project's `parts/` folder, with the designs they
/// link that are outside the project too. Found first (`find`), then their
/// texts made (`prepare`), then written (`write`).
#[doc(hidden)]
pub struct LinkedCopies {
    /// The project (or the design's folder) that is followed.
    root: PathBuf,
    /// Where the copies go.
    folder: PathBuf,
    /// The copies by their sources (a design linked twice is copied once,
    /// and a loop of links ends); with `for_copy` also the design that
    /// brings them, which its own copy stands for.
    copies: BTreeMap<PathBuf, PathBuf>,
    /// The names given, before their files are written.
    taken: BTreeSet<PathBuf>,
    /// Every file to copy, the one asked for first: (from, to).
    order: Vec<(PathBuf, PathBuf)>,
    /// The sources, each after the designs it links (but for a loop).
    linked_first: Vec<PathBuf>,
    /// The sources' texts, or why one cannot be read.
    originals: BTreeMap<PathBuf, Result<String, String>>,
    /// The copies' texts by their sources.
    texts: BTreeMap<PathBuf, String>,
}

/// The files [`LinkedCopies::write`] made.
#[doc(hidden)]
pub struct WrittenCopies {
    files: Vec<PathBuf>,
    /// The copies' folder when it was made for them.
    folder: Option<PathBuf>,
}

impl WrittenCopies {
    /// Takes the copies away again: what they were made for was not
    /// written.
    #[doc(hidden)]
    pub fn undo(self) {
        for file in &self.files {
            let _ = std::fs::remove_file(file);
        }
        if let Some(folder) = &self.folder {
            // Only when nothing else came into it.
            let _ = std::fs::remove_dir(folder);
        }
    }
}

impl LinkedCopies {
    fn for_project(root: PathBuf) -> Self {
        Self {
            folder: root.join(LINK_COPY_FOLDER),
            root,
            copies: BTreeMap::new(),
            taken: BTreeSet::new(),
            order: Vec::new(),
            linked_first: Vec::new(),
            originals: BTreeMap::new(),
            texts: BTreeMap::new(),
        }
    }

    /// The copies that a copy at `target` of the design read from `source`,
    /// which links `links`, brings along (mitcad#6383). None in the same
    /// project, or when no linked file outside the target's is there.
    #[doc(hidden)]
    pub fn for_copy(
        links: &[String],
        source: &Path,
        target: &Path,
    ) -> Result<Option<Self>, ModelError> {
        let source = absolute(&source.to_string_lossy(), None)?;
        let target = absolute(&target.to_string_lossy(), None)?;
        let (Some(from), Some(to)) = (source.parent(), target.parent()) else {
            return Ok(None);
        };
        let Some(root) = link_root(to) else {
            return Ok(None);
        };
        if link_root(from).as_ref() == Some(&root) {
            return Ok(None);
        }
        let mut copies = Self::for_project(root);
        // A linked design that links the original back links the copy.
        copies.copies.insert(source.clone(), target.clone());
        copies.taken.insert(target.clone());
        for link in links {
            copies.find_linked(link, from)?;
        }
        Ok((!copies.order.is_empty()).then_some(copies))
    }

    fn inside(&self, file: &Path) -> bool {
        file != self.root && file.starts_with(&self.root)
    }

    /// The files to copy, in the order found.
    #[doc(hidden)]
    pub fn sources(&self) -> Vec<PathBuf> {
        self.order.iter().map(|(from, _)| from.clone()).collect()
    }

    /// The copies: (from, to), in the order found.
    #[doc(hidden)]
    pub fn copied(&self) -> &[(PathBuf, PathBuf)] {
        &self.order
    }

    /// Finds the file a link names from the folder `from`. One in the
    /// project is linked where it is; one that is not there cannot be
    /// copied, and its component keeps its bodies.
    fn find_linked(&mut self, link: &str, from: &Path) -> Result<(), ModelError> {
        let linked = absolute(link, Some(from))?;
        if !self.inside(&linked) && linked.is_file() {
            self.find(&linked)?;
        }
        Ok(())
    }

    /// Gives `source` (absolute, normalized, outside the project) a copy,
    /// and the designs it links that are outside too.
    fn find(&mut self, source: &Path) -> Result<(), ModelError> {
        if self.copies.contains_key(source) {
            return Ok(());
        }
        let target = self.free_target(&label(source));
        self.copies.insert(source.to_path_buf(), target.clone());
        self.taken.insert(target.clone());
        // Listed before the designs it links: the file asked for first.
        self.order.push((source.to_path_buf(), target));
        let text = std::fs::read_to_string(source).map_err(|e| e.to_string());
        let links = text
            .as_deref()
            .map(crate::file::linked_paths)
            .unwrap_or_default();
        self.originals.insert(source.to_path_buf(), text);
        let from = source.parent().unwrap_or(Path::new(""));
        for link in links {
            self.find_linked(&link, from)?;
        }
        self.linked_first.push(source.to_path_buf());
        Ok(())
    }

    /// Makes the copies' texts, nothing written: their links and what they
    /// refer to in their own project's store. An error when a file cannot
    /// be read or copied whole.
    #[doc(hidden)]
    pub fn prepare(&mut self) -> Result<(), ModelError> {
        for source in self.linked_first.clone() {
            let label = label(&source);
            let text = match &self.originals[&source] {
                Ok(text) => text,
                Err(e) => return Err(invalid(format!("cannot read {label}: {e}"))),
            };
            let from = source.parent().unwrap_or(Path::new(""));
            let copy = crate::file::relinked_text(text, &source, |state| {
                self.relink(state, from, &self.folder)
            })
            .map_err(|e| invalid(format!("{label} cannot be copied: {e}")))?;
            let copy = copy.unwrap_or_else(|| text.clone());
            self.texts.insert(source, copy);
        }
        Ok(())
    }

    /// Changes the files a design names from its folder `from` to what its
    /// copy in the folder `to` names: the copies, files of the project by
    /// their paths from there, and others by their whole paths. A linked
    /// component that was up to date with its design's file is up to date
    /// with the copy. Returns whether anything changed.
    pub(crate) fn relink(&self, state: &mut DocState, from: &Path, to: &Path) -> bool {
        let mut changed = false;
        for component in &mut state.assembly.components {
            if component.library.is_none()
                && let Some(link) = component.link.as_mut()
                && let Some(now) = self.copy_digest(link, from)
                && now != link.digest
            {
                link.digest = now;
                changed = true;
            }
        }
        state.for_each_file_path(&mut |path: &mut String| {
            if let Some(new) = self.named(path, from, to)
                && new != *path
            {
                *path = new;
                changed = true;
            }
        });
        changed
    }

    /// The digest of the copy of the file `link` names, when the component
    /// took its bodies from that file as it is now. None for a file not
    /// copied, one changed since, or one of a loop whose copy is not made
    /// yet: those are read again.
    fn copy_digest(&self, link: &ExternalLink, from: &Path) -> Option<String> {
        let file = normalized(&resolve_path(&link.path, Some(from)));
        let copy = self.copies.get(&file)?;
        let before = self.originals.get(&file)?.as_ref().ok()?;
        let after = self.texts.get(&file)?;
        let digest_of = |text: &str, file: &Path| match &link.board {
            Some(options) => board_digest(text, file, options),
            None => digest_now(&link.digest, text),
        };
        (digest_of(before, &file) == link.digest).then(|| digest_of(after, copy))
    }

    /// What the copy in the folder `to` calls the file that `path` names
    /// from the folder `from`.
    fn named(&self, path: &str, from: &Path, to: &Path) -> Option<String> {
        if path.is_empty() {
            return None;
        }
        let file = normalized(&resolve_path(path, Some(from)));
        let to = normalized(to);
        let whole = |file: &Path| file.to_string_lossy().into_owned();
        Some(match self.copies.get(&file) {
            Some(copy) => relative_path(copy, &to).unwrap_or_else(|| whole(copy)),
            None if self.inside(&file) => relative_path(&file, &to).unwrap_or_else(|| whole(&file)),
            None => whole(&file),
        })
    }

    /// Writes the copies, over no file; when one cannot be written those
    /// before it are taken away again.
    #[doc(hidden)]
    pub fn write(&self) -> Result<WrittenCopies, ModelError> {
        let made = !self.folder.exists();
        std::fs::create_dir_all(&self.folder)
            .map_err(|e| invalid(format!("cannot make the folder for the copies: {e}")))?;
        let mut written = WrittenCopies {
            files: Vec::new(),
            folder: made.then(|| self.folder.clone()),
        };
        for (source, target) in &self.order {
            let done = std::fs::File::create_new(target).and_then(|mut file| {
                written.files.push(target.clone());
                file.write_all(self.texts[source].as_bytes())
            });
            if let Err(e) = done {
                written.undo();
                let label = label(source);
                return Err(invalid(format!(
                    "cannot write the copy of {label} into the project: {e}"
                )));
            }
        }
        Ok(written)
    }

    /// `name` in the copies' folder, else `stem_2.ext`, `stem_3.ext`, ...:
    /// the first that is neither a file there nor given in this run.
    fn free_target(&self, name: &str) -> PathBuf {
        let free = |candidate: &PathBuf| !candidate.exists() && !self.taken.contains(candidate);
        let first = self.folder.join(name);
        if free(&first) {
            return first;
        }
        let path = Path::new(name);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("design");
        let extension = path.extension().and_then(|e| e.to_str());
        (2..)
            .map(|n| {
                self.folder.join(match extension {
                    Some(ext) => format!("{stem}_{n}.{ext}"),
                    None => format!("{stem}_{n}"),
                })
            })
            .find(free)
            .expect("a free name")
    }
}
