// SPDX-License-Identifier: MIT
//! The documents an `.f3d` design refers to (its components of other
//! documents, mitcad#196), found in local files:
//!
//! - a file given for a document (`reference_files`: the application's
//!   file dialog, by the document's URN);
//! - the reference folder next to the design (`<design> vN.refs/`, or a
//!   folder given with `references`): its `references.json` maps the
//!   documents' version ids (the URNs the design names them by) to their
//!   files, for the whole tree of references; the design the folder was
//!   made for (the tree's root) is the file beside the folder (`<design>
//!   vN.f3d`, mitcad#4004: the source of a derive of a design opened from
//!   the folder);
//! - another design of the same `.f3z` package: the one its
//!   `DesignDescription.json` names for the document's URN (mitcad#229;
//!   the same document at another version after that), else the one whose
//!   `Manifest.dat` lists the GUID the design keeps after the URN (and the
//!   fewest GUIDs), never the package's root design or one being imported;
//! - any `.f3d` file of those folders whose `Manifest.dat` lists the GUID
//!   the design keeps after the document's URN (so a file is found without
//!   `references.json`, and a chosen file's folder is searched for the
//!   other documents);
//! - last, an `.f3d` file in the design's own folder (mitcad#3539: an
//!   ordinary folder holding the assembly and its documents side by side)
//!   that is the document itself: its manifest lists the GUID, it does not
//!   refer to that document, and no other such file lists fewer of its
//!   GUIDs; one named for the version the design uses before the others.
//!   Several such files, or none, leave the document missing (the
//!   application asks for it); the design's own file and those of the
//!   designs being imported around it are never taken.
//!
//! The import (`mitcad-ffi`) then imports each found document on its own,
//! with its own references, and fills the components standing for its
//! components ([`crate::references`]). [`list`] lists the documents and
//! where they are without importing anything, for the application to ask
//! for the missing ones (`list_references`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_f3d_design::{build::urn_version, manifest_guids, referenced_documents};
use mitcad_f3d_file::F3dFile;

/// Whether `references.json`'s `format` names a reference folder: the
/// exporter that writes these folders names it `mitcad-<source>-references`.
fn is_reference_format(name: &str) -> bool {
    name.starts_with("mitcad-") && name.ends_with("-references")
}

/// How deep references of references are followed.
pub const MAX_DEPTH: usize = 16;

/// The most `.f3d` files of the folders whose manifests are read to find a
/// document by its GUID, and the largest such file (bytes).
const MAX_SCANNED: usize = 500;
const MAX_SCANNED_SIZE: u64 = 512 << 20;

/// A node of `references.json`'s tree (unknown keys are left alone).
#[derive(Debug, Deserialize)]
struct Node {
    name: Option<String>,
    #[serde(rename = "versionId")]
    version_id: Option<String>,
    version: Option<u32>,
    file: Option<String>,
    #[serde(default)]
    children: Vec<Node>,
}

#[derive(Debug, Deserialize)]
struct FolderFile {
    format: Option<String>,
    design: Option<Node>,
}

/// A document's entry of a reference folder.
#[derive(Debug, Clone)]
struct Entry {
    name: Option<String>,
    version: Option<u32>,
    /// Its file, where the folder has it.
    file: Option<PathBuf>,
}

/// Where a document's file was found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// The file (None: not found).
    pub file: Option<PathBuf>,
    /// The design of an `.f3z` package to import.
    pub design: Option<String>,
    /// How it was found.
    pub how: Option<&'static str>,
    /// Its name and version, where a reference folder gives them.
    pub name: Option<String>,
    pub version: Option<u32>,
    /// Where the file is of another version of the document than the
    /// design uses.
    pub note: Option<String>,
}

/// A design of an `.f3z` package: its label and its manifest's GUIDs.
type PackageDesign = (String, Vec<String>);

/// An `.f3z` package's designs (the design imported is one of them).
#[derive(Debug, Default)]
struct Package {
    path: PathBuf,
    /// Its designs with their manifests' GUIDs.
    designs: Vec<PackageDesign>,
    /// The root design's label (`Manifest.json`).
    root: Option<String>,
    /// The designs its `DesignDescription.json` lists: (URN, label, name).
    described: Vec<(String, String, Option<String>)>,
}

/// Finds the documents of one import (shared by the imports of the
/// documents it refers to).
#[derive(Debug, Default)]
pub struct Resolver {
    folders: Vec<PathBuf>,
    files: HashMap<String, PathBuf>,
    entries: HashMap<String, Entry>,
    /// The scanned files' manifest GUIDs.
    scanned: HashMap<PathBuf, Vec<String>>,
    /// The `.f3z` package imported.
    package: Option<Package>,
    /// The design's own file (canonical), never taken for a document it
    /// refers to.
    own: Option<PathBuf>,
    warnings: Vec<String>,
    /// The folder the design is in, searched last for a document that is
    /// a file of it itself (mitcad#3539).
    beside: Option<PathBuf>,
    /// The files of the designs being imported around this one
    /// (canonical): never taken for a document found beside the design.
    importing: Vec<PathBuf>,
    /// The GUIDs of the documents each scanned file refers to itself (None:
    /// its design could not be read).
    refers: HashMap<PathBuf, Option<Vec<String>>>,
}

/// What the design's own folder holds for a document.
enum Beside {
    None,
    /// The one file that is the document.
    Found(PathBuf),
    /// Several files that could be it.
    Several,
}

/// The folder the file `path` is in, as the path names it (the current
/// folder for a bare file name).
fn folder_of(path: &Path) -> Option<PathBuf> {
    match path.parent()? {
        p if p.as_os_str().is_empty() => Some(PathBuf::from(".")),
        p => Some(p.to_path_buf()),
    }
}

/// The message of a document several files beside the design could be.
const SEVERAL_BESIDE: &str = "several files in the design's folder could be this document";

/// Whether `folder` is a reference folder: it holds a `references.json`
/// of the reference format.
fn is_reference_folder(folder: &Path) -> bool {
    std::fs::read_to_string(folder.join("references.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<FolderFile>(&t).ok())
        .is_some_and(|f| f.format.as_deref().is_none_or(is_reference_format))
}

impl Resolver {
    /// `folders`, the reference folder next to `path` (`<design>
    /// vN.refs`), then the folder `path` is in where that is a reference
    /// folder itself (a design of another design's reference folder: the
    /// documents it refers to are beside it, mitcad#3120), and the files
    /// given by URN; last the folder `path` is in, for the documents that
    /// are files of it themselves (mitcad#3539).
    pub fn new(path: &Path, folders: &[String], files: &HashMap<String, String>) -> Self {
        let mut r = Resolver {
            own: std::fs::canonicalize(path).ok(),
            beside: folder_of(path),
            ..Resolver::default()
        };
        for f in folders {
            r.add_folder(Path::new(f));
        }
        let next = path.with_extension("refs");
        if next.is_dir() {
            r.add_folder(&next);
        }
        if let Some(folder) = path.parent()
            && is_reference_folder(folder)
        {
            r.add_folder(folder);
        }
        for (urn, file) in files {
            r.files.insert(urn.clone(), PathBuf::from(file));
            if let Some(folder) = Path::new(file).parent() {
                r.add_folder(folder);
            }
        }
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("f3z"))
            && let Ok(package) = mitcad_f3d_design::package(path)
            // Each design's manifest, one design inflated at a time
            // (mitcad#923).
            && let Ok(designs) = package
                .documents()
                .map(|doc| doc.map(|doc| (doc.label().to_owned(), manifest_guids(&doc))))
                .collect::<Result<Vec<_>, String>>()
        {
            r.package = Some(Package {
                path: path.to_path_buf(),
                designs,
                root: package.root,
                described: package
                    .described
                    .into_iter()
                    .map(|(label, d)| (d.urn, label, d.name))
                    .collect(),
            });
        }
        r
    }

    /// The root design of the `.f3z` package imported, where its
    /// `Manifest.json` names it.
    pub fn package_root(&self) -> Option<&str> {
        self.package.as_ref()?.root.as_deref()
    }

    /// The design of the package `DesignDescription.json` names for `urn`
    /// (the same document at another version after that): its label, its
    /// name and its version where it is another one.
    fn described(&self, urn: &str) -> Option<(String, Option<String>, Option<u32>)> {
        let package = self.package.as_ref()?;
        if let Some((_, label, name)) = package.described.iter().find(|(u, _, _)| u == urn) {
            return Some((label.clone(), name.clone(), None));
        }
        let base = urn.split('?').next().unwrap_or(urn);
        package
            .described
            .iter()
            .filter(|(u, _, _)| u.split('?').next() == Some(base))
            .max_by_key(|(u, _, _)| urn_version(u))
            .map(|(u, label, name)| (label.clone(), name.clone(), urn_version(u)))
    }

    /// Searches `folder` too (its `references.json` and its `.f3d` files).
    pub fn add_folder(&mut self, folder: &Path) {
        let folder = folder.to_path_buf();
        if self.folders.contains(&folder) || !folder.is_dir() {
            return;
        }
        let list = folder.join("references.json");
        if list.is_file() {
            match std::fs::read_to_string(&list)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<FolderFile>(&t).map_err(|e| e.to_string()))
            {
                Ok(f) if f.format.as_deref().is_none_or(is_reference_format) => {
                    if let Some(design) = &f.design {
                        self.read_node(&folder, design);
                        self.read_folder_design(&folder, design);
                    }
                }
                Ok(f) => self.warnings.push(format!(
                    "{}: unknown format {}",
                    list.display(),
                    f.format.unwrap_or_default()
                )),
                Err(e) => self.warnings.push(format!("{}: {e}", list.display())),
            }
        }
        self.folders.push(folder);
    }

    fn read_node(&mut self, folder: &Path, node: &Node) {
        if let Some(id) = &node.version_id {
            let file = node
                .file
                .as_ref()
                .map(|f| folder.join(f))
                .filter(|f| f.is_file());
            let entry = self.entries.entry(id.clone()).or_insert(Entry {
                name: None,
                version: None,
                file: None,
            });
            entry.name = entry.name.take().or_else(|| node.name.clone());
            entry.version = entry.version.or(node.version);
            entry.file = entry.file.take().or(file);
        }
        for child in &node.children {
            self.read_node(folder, child);
        }
    }

    /// The file of the design a reference folder was made for (its tree's
    /// root, which names no file): `<design> vN.f3d` beside the folder
    /// `<design> vN.refs`, of the version the folder gives it where both
    /// name one. A design of the folder finds it as a document it names
    /// (mitcad#4004: a derive made in that design is placed by its
    /// occurrence tree; without it, the derive of a design opened from the
    /// folder had no placement).
    fn read_folder_design(&mut self, folder: &Path, node: &Node) {
        let Some(id) = &node.version_id else { return };
        if node.file.is_some() || !folder.extension().is_some_and(|e| e == "refs") {
            return;
        }
        let file = folder.with_extension("f3d");
        let named = stem_version(&file.to_string_lossy());
        if !file.is_file() || matches!((named, node.version), (Some(a), Some(b)) if a != b) {
            return;
        }
        if let Some(entry) = self.entries.get_mut(id) {
            entry.file.get_or_insert(file);
        }
    }

    /// The folders searched, as given to the imports of the documents.
    pub fn folders(&self) -> Vec<String> {
        self.folders
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect()
    }

    /// The files given by URN.
    pub fn files(&self) -> HashMap<String, String> {
        self.files
            .iter()
            .map(|(u, f)| (u.clone(), f.to_string_lossy().into_owned()))
            .collect()
    }

    /// Problems with the reference folders.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The files of the designs being imported around this one: never
    /// taken for a document found in the design's own folder.
    pub fn set_importing(&mut self, files: &[PathBuf]) {
        self.importing = files
            .iter()
            .map(|f| std::fs::canonicalize(f).unwrap_or_else(|_| f.clone()))
            .collect();
    }

    /// The documents of the design `path` are looked for next, with the
    /// designs `around` being imported around it (the listing follows the
    /// documents' own references with one resolver).
    fn design_at(&mut self, path: &Path, around: &[PathBuf]) {
        self.beside = folder_of(path);
        self.set_importing(around);
    }

    /// Where the document `urn` (whose file's manifest lists
    /// `document_guid`) is.
    pub fn resolve(&mut self, urn: &str, document_guid: Option<&str>) -> Found {
        self.resolve_avoiding(urn, document_guid, &[])
    }

    /// [`Resolver::resolve`] where the designs of the package labelled
    /// `avoid` (those being imported) are not taken for a document by its
    /// GUID: an assembly's manifest lists the GUIDs of the documents it
    /// refers to as well as its own.
    pub fn resolve_avoiding(
        &mut self,
        urn: &str,
        document_guid: Option<&str>,
        avoid: &[String],
    ) -> Found {
        let entry = self.entries.get(urn).cloned();
        let mut found = Found {
            name: entry.as_ref().and_then(|e| e.name.clone()),
            version: entry
                .as_ref()
                .and_then(|e| e.version)
                .or_else(|| urn_version(urn)),
            ..Found::default()
        };
        if let Some(file) = self.files.get(urn).filter(|f| f.is_file()) {
            found.file = Some(file.clone());
            found.how = Some("chosen");
            return found;
        }
        // The package's own map of its designs (mitcad#229).
        if let Some((label, name, version)) = self.described(urn)
            && let Some(package) = &self.package
        {
            if name.is_some() {
                found.name = name;
            }
            found.note = version.and_then(|v| other_version(Some(v), found.version));
            found.file = Some(package.path.clone());
            found.design = Some(label);
            found.how = Some("package");
            return found;
        }
        if let Some(file) = entry.and_then(|e| e.file) {
            found.file = Some(file);
            found.how = Some("reference folder");
            return found;
        }
        // The same document at another version (a folder made for another
        // version of the design).
        let base = urn.split('?').next().unwrap_or(urn);
        let mut others: Vec<(&String, &Entry)> = self
            .entries
            .iter()
            .filter(|(id, e)| id.split('?').next() == Some(base) && e.file.is_some())
            .collect();
        others.sort_by_key(|(_, e)| e.version);
        if let Some((_, other)) = others.last() {
            found.name = found.name.take().or_else(|| other.name.clone());
            found.note = other_version(other.version, found.version);
            found.file = other.file.clone();
            found.how = Some("reference folder");
            return found;
        }
        let Some(guid) = document_guid
            .map(str::to_lowercase)
            .filter(|g| !g.is_empty())
        else {
            return found;
        };
        // Without the package's map: a design of it whose manifest lists the
        // GUID, other than its root and those being imported. A design's
        // manifest lists the GUIDs of the documents it refers to as well as
        // its own, so of those that list it the one listing the fewest is the
        // document itself (those referring to it list its GUIDs and more).
        if let Some(package) = &self.package
            && let Some((label, _)) = package
                .designs
                .iter()
                .filter(|(label, g)| {
                    g.contains(&guid)
                        && package.root.as_ref() != Some(label)
                        && !avoid.contains(label)
                })
                .min_by_key(|(_, g)| g.len())
        {
            found.name = found.name.take().or_else(|| {
                package
                    .described
                    .iter()
                    .find(|(_, l, _)| l == label)
                    .and_then(|(_, _, n)| n.clone())
            });
            found.file = Some(package.path.clone());
            found.design = Some(label.clone());
            found.how = Some("package");
            return found;
        }
        if let Some(file) = self.by_guid(&guid, found.version) {
            let named = stem_version(&file.to_string_lossy());
            found.note = named.and_then(|v| other_version(Some(v), found.version));
            found.file = Some(file);
            found.how = Some("by its GUID");
            return found;
        }
        // Last, the design's own folder (mitcad#3539).
        match self.beside(&guid, found.version) {
            Beside::Found(file) => {
                let named = stem_version(&file.to_string_lossy());
                found.note = named.and_then(|v| other_version(Some(v), found.version));
                found.file = Some(file);
                found.how = Some("beside the design");
            }
            Beside::Several => found.note = Some(SEVERAL_BESIDE.to_owned()),
            Beside::None => {}
        }
        found
    }

    /// The GUIDs `file`'s manifest lists (read once).
    fn manifest(&mut self, file: &Path) -> &[String] {
        self.scanned.entry(file.to_path_buf()).or_insert_with(|| {
            F3dFile::open(file)
                .map(|f| manifest_guids(&f))
                .unwrap_or_default()
        })
    }

    /// The GUIDs of the documents `file`'s design refers to (read once;
    /// None: its design cannot be read).
    fn referred(&mut self, file: &Path) -> Option<&[String]> {
        self.refers
            .entry(file.to_path_buf())
            .or_insert_with(|| {
                let doc = F3dFile::open(file).ok()?;
                let documents = referenced_documents(&doc).ok()?;
                Some(documents.into_iter().map(|d| d.document_guid).collect())
            })
            .as_deref()
    }

    /// The `.f3d` file of the design's own folder that is the document of
    /// `guid` (mitcad#3539), where the folder is none searched already: of
    /// the files whose manifests list the GUID and whose designs do not
    /// refer to it (those place the document, they are not it), those
    /// named for `version` (`… v<version>.f3d`) where there are, then
    /// without those listing all the GUIDs of another one and more (a
    /// design lists the GUIDs of the documents it refers to as well as its
    /// own). Never the design's own file or one being imported around it.
    fn beside(&mut self, guid: &str, version: Option<u32>) -> Beside {
        let Some(folder) = self.beside.clone() else {
            return Beside::None;
        };
        let canonical = std::fs::canonicalize(&folder).ok();
        if self
            .folders
            .iter()
            .any(|f| f == &folder || std::fs::canonicalize(f).ok() == canonical)
        {
            return Beside::None;
        }
        let Ok(dir) = std::fs::read_dir(&folder) else {
            return Beside::None;
        };
        let mut files: Vec<PathBuf> = dir
            .flatten()
            .filter(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("f3d"))
                    && e.metadata()
                        .is_ok_and(|m| m.is_file() && m.len() <= MAX_SCANNED_SIZE)
            })
            .map(|e| e.path())
            .filter(|p| {
                let canonical = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                self.own.as_ref() != Some(&canonical) && !self.importing.contains(&canonical)
            })
            .collect();
        files.sort();
        files.truncate(MAX_SCANNED);
        let mut matching: Vec<(PathBuf, Vec<String>)> = Vec::new();
        for p in files {
            let guids = self.manifest(&p).to_vec();
            if !guids.iter().any(|g| g == guid) {
                continue;
            }
            // A design that cannot be read is not known to be the document.
            if self
                .referred(&p)
                .is_some_and(|r| !r.iter().any(|g| g == guid))
            {
                matching.push((p, guids));
            }
        }
        let named: Vec<&(PathBuf, Vec<String>)> = matching
            .iter()
            .filter(|(p, _)| version.is_some() && stem_version(&p.to_string_lossy()) == version)
            .collect();
        let pool: Vec<&(PathBuf, Vec<String>)> = if named.is_empty() {
            matching.iter().collect()
        } else {
            named
        };
        let kept: Vec<&PathBuf> = pool
            .iter()
            .filter(|(_, g)| {
                !pool
                    .iter()
                    .any(|(_, o)| o.len() < g.len() && o.iter().all(|x| g.contains(x)))
            })
            .map(|(p, _)| p)
            .collect();
        match kept.as_slice() {
            [] => Beside::None,
            [one] => Beside::Found((*one).clone()),
            _ => Beside::Several,
        }
    }

    /// The `.f3d` file of the folders whose manifest lists `guid`; files
    /// named for `version` (`… v<version>.f3d`) first.
    fn by_guid(&mut self, guid: &str, version: Option<u32>) -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        for folder in &self.folders {
            let Ok(dir) = std::fs::read_dir(folder) else {
                continue;
            };
            for e in dir.flatten() {
                let p = e.path();
                // (The design's own manifest lists the GUIDs of the
                // documents it refers to too.)
                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("f3d"))
                    && e.metadata()
                        .is_ok_and(|m| m.is_file() && m.len() <= MAX_SCANNED_SIZE)
                    && (self.own.is_none() || std::fs::canonicalize(&p).ok() != self.own)
                {
                    candidates.push(p);
                }
            }
        }
        let suffix = version.map(|v| format!(" v{v}"));
        candidates.sort_by_key(|p| {
            let named = suffix.as_ref().is_some_and(|s| {
                p.file_stem()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(s.as_str()))
            });
            (!named, p.clone())
        });
        candidates.dedup();
        for p in candidates.into_iter().take(MAX_SCANNED) {
            if !self.scanned.contains_key(&p) {
                let guids = F3dFile::open(&p)
                    .map(|f| manifest_guids(&f))
                    .unwrap_or_default();
                self.scanned.insert(p.clone(), guids);
            }
            if self.scanned[&p].iter().any(|g| g == guid) {
                return Some(p);
            }
        }
        None
    }
}

/// The documents a design refers to and where their files are, those
/// found followed into their own references (`list_references`; the
/// application asks for the missing ones): `{"documents": [{"document",
/// "name", "version", "occurrences", "file", "found", "parent",
/// "depth"}], "folders": [...]}`.
pub fn list(
    path: &str,
    folders: &[String],
    files: &HashMap<String, String>,
) -> Result<Value, String> {
    let mut resolver = Resolver::new(Path::new(path), folders, files);
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut around: Vec<PathBuf> = Vec::new();
    list_file(
        &mut resolver,
        Path::new(path),
        None,
        None,
        0,
        &mut seen,
        &mut around,
        &mut out,
    )?;
    Ok(json!({
        "documents": out,
        "folders": resolver.folders(),
        "warnings": resolver.warnings(),
    }))
}

#[allow(clippy::too_many_arguments)]
fn list_file(
    resolver: &mut Resolver,
    path: &Path,
    design: Option<&str>,
    parent: Option<&str>,
    depth: usize,
    seen: &mut Vec<String>,
    around: &mut Vec<PathBuf>,
    out: &mut Vec<Value>,
) -> Result<(), String> {
    let package = mitcad_f3d_design::package(path)?;
    // A package's root design where its manifest names it.
    let index = match design.or(package.root.as_deref()) {
        Some(label) => package.position(label),
        None => (!package.is_empty()).then_some(0),
    };
    let Some(index) = index else {
        return Ok(());
    };
    // Only that design is inflated, and it is let go before the documents
    // it refers to are listed (mitcad#923).
    let doc = package.open(index)?;
    let avoid = [doc.label().to_owned()];
    let references = referenced_documents(&doc)?;
    drop(doc);
    drop(package);
    // The design's own folder and the designs around it, as its own
    // import's resolver has them (mitcad#3539: the listing and the import
    // find the same files).
    around.push(path.to_path_buf());
    for r in references {
        if r.occurrences == 0 || seen.contains(&r.urn) {
            continue;
        }
        seen.push(r.urn.clone());
        resolver.design_at(path, around);
        let found = resolver.resolve_avoiding(&r.urn, Some(&r.document_guid), &avoid);
        out.push(json!({
            "document": r.urn,
            "name": found.name.clone().or_else(|| found.file.as_ref().map(|f| stem_name(&f.to_string_lossy()))),
            "note": found.note,
            "version": found.version.or(r.version),
            "occurrences": r.occurrences,
            "file": found.file.as_ref().map(|f| f.to_string_lossy().into_owned()),
            "design": found.design,
            "found": found.how,
            "parent": parent,
            "depth": depth,
        }));
        if depth + 1 < MAX_DEPTH
            && let Some(file) = &found.file
        {
            // A file that cannot be read is reported by the import.
            let _ = list_file(
                resolver,
                file,
                found.design.as_deref(),
                Some(&r.urn),
                depth + 1,
                seen,
                around,
                out,
            );
        }
    }
    around.pop();
    Ok(())
}

/// The version a file's name gives: `Part v2.f3d` is version 2.
fn stem_version(file: &str) -> Option<u32> {
    let stem = Path::new(file).file_stem()?.to_string_lossy().into_owned();
    stem.rsplit_once(" v")?.1.parse().ok()
}

/// The note of a file of version `file` of a document of which the
/// design uses version `wanted`.
fn other_version(file: Option<u32>, wanted: Option<u32>) -> Option<String> {
    match (file, wanted) {
        (Some(f), Some(w)) if f != w => Some(format!(
            "the file is version {f} of the document; the design uses version {w}"
        )),
        _ => None,
    }
}

/// A document's name from its file's: `Part v2.f3d` is `Part`.
pub fn stem_name(file: &str) -> String {
    let stem = Path::new(file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    match stem.rsplit_once(" v") {
        Some((name, v)) if !name.is_empty() && v.chars().all(|c| c.is_ascii_digit()) => {
            name.to_owned()
        }
        _ => stem,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_f3d::testreferences::{self as t, ASSEMBLY, HOLDER, PART};

    /// The test assembly and its reference folder in a new folder.
    fn write_files(name: &str) -> PathBuf {
        let dir = mitcad_model::testing::unique_temp_path(&format!("references-{name}"));
        for (path, data) in t::files() {
            let p = dir.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        }
        dir
    }

    #[test]
    fn documents_are_found_in_the_reference_folder_and_by_their_guids() {
        let dir = write_files("found");
        let assembly = dir.join(t::file_name(&ASSEMBLY));
        let listed = list(&assembly.to_string_lossy(), &[], &HashMap::new()).unwrap();
        let docs = listed["documents"].as_array().unwrap();
        // The part and the holder, then the holder's part (listed once).
        assert_eq!(docs.len(), 2, "{listed}");
        assert_eq!(docs[0]["document"], PART.urn);
        assert_eq!(docs[0]["name"], "Part");
        assert_eq!(docs[0]["version"], 2);
        assert_eq!(docs[0]["found"], "reference folder");
        assert_eq!(docs[1]["document"], HOLDER.urn);
        assert_eq!(docs[1]["occurrences"], 2);

        // Without references.json the manifests' GUIDs tell the files.
        let refs = dir.join("Assembly v1.refs");
        std::fs::remove_file(refs.join("references.json")).unwrap();
        let mut resolver = Resolver::new(&assembly, &[], &HashMap::new());
        let found = resolver.resolve(HOLDER.urn, Some(HOLDER.document_guid));
        assert_eq!(found.how, Some("by its GUID"));
        assert_eq!(found.file, Some(refs.join(t::file_name(&HOLDER))));
        assert_eq!(found.name, None);
        assert_eq!(found.version, Some(1));

        // A folder elsewhere: nothing found until a file of it is chosen.
        let elsewhere = dir.join("elsewhere");
        std::fs::rename(&refs, &elsewhere).unwrap();
        let mut resolver = Resolver::new(&assembly, &[], &HashMap::new());
        assert_eq!(
            resolver.resolve(PART.urn, Some(PART.document_guid)).file,
            None
        );
        let chosen = HashMap::from([(
            HOLDER.urn.to_owned(),
            elsewhere
                .join(t::file_name(&HOLDER))
                .to_string_lossy()
                .into_owned(),
        )]);
        let mut resolver = Resolver::new(&assembly, &[], &chosen);
        assert_eq!(resolver.resolve(HOLDER.urn, None).how, Some("chosen"));
        let part = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!(part.file, Some(elsewhere.join(t::file_name(&PART))));
        // A GUID no file has.
        assert_eq!(resolver.resolve("urn:x?version=1", Some("0000")).file, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A design opened from another design's reference folder (mitcad#3120):
    /// the documents it refers to are beside it, in that folder, which has
    /// no reference folder of its own for it.
    #[test]
    fn a_design_of_a_reference_folder_finds_its_documents_beside_it() {
        let dir = write_files("beside");
        let refs = dir.join("Assembly v1.refs");
        let holder = refs.join(t::file_name(&HOLDER));
        let listed = list(&holder.to_string_lossy(), &[], &HashMap::new()).unwrap();
        let docs = listed["documents"].as_array().unwrap();
        assert_eq!(docs.len(), 1, "{listed}");
        assert_eq!(docs[0]["document"], PART.urn);
        assert_eq!(docs[0]["name"], "Part");
        assert_eq!(docs[0]["found"], "reference folder");
        assert_eq!(
            docs[0]["file"],
            refs.join(t::file_name(&PART)).to_string_lossy().as_ref()
        );

        // By the GUID the design's own manifest lists too, its own file is
        // never taken for the document (it sorts first here).
        std::fs::write(&holder, t::holder_listing(&[PART.document_guid])).unwrap();
        let mut resolver = Resolver::new(&holder, &[], &HashMap::new());
        let found = resolver.resolve("urn:mitcad.test:x", Some(PART.document_guid));
        assert_eq!(found.how, Some("by its GUID"));
        assert_eq!(found.file, Some(refs.join(t::file_name(&PART))));

        // A folder without references.json is no reference folder: the
        // design's own folder is searched last, for the file that is the
        // document itself (mitcad#3539).
        std::fs::remove_file(refs.join("references.json")).unwrap();
        let mut resolver = Resolver::new(&holder, &[], &HashMap::new());
        let found = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!(found.how, Some("beside the design"));
        assert_eq!(found.file, Some(refs.join(t::file_name(&PART))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A design opened from another design's reference folder finds that
    /// design (the folder's root, which names no file) beside the folder
    /// (mitcad#4004: the source design of its derive, read for the derive's
    /// placement); not where the file beside it is of another version.
    #[test]
    fn a_design_of_a_reference_folder_finds_the_design_it_was_made_for() {
        let dir = write_files("made-for");
        let refs = dir.join("Assembly v1.refs");
        let holder = refs.join(t::file_name(&HOLDER));
        let mut resolver = Resolver::new(&holder, &[], &HashMap::new());
        let found = resolver.resolve(ASSEMBLY.urn, Some(ASSEMBLY.document_guid));
        assert_eq!(found.how, Some("reference folder"));
        assert_eq!(found.file, Some(dir.join(t::file_name(&ASSEMBLY))));
        assert_eq!(found.name.as_deref(), Some("Assembly"));
        // The assembly opened itself: the same file for its own URN.
        let assembly = dir.join(t::file_name(&ASSEMBLY));
        let mut resolver = Resolver::new(&assembly, &[], &HashMap::new());
        assert_eq!(
            resolver.resolve(ASSEMBLY.urn, None).file,
            Some(assembly.clone())
        );

        // A file beside the folder named for another version is not it.
        let other = dir.join("Assembly v2.refs");
        std::fs::rename(&refs, &other).unwrap();
        std::fs::rename(&assembly, dir.join("Assembly v2.f3d")).unwrap();
        let holder = other.join(t::file_name(&HOLDER));
        let mut resolver = Resolver::new(&holder, &[], &HashMap::new());
        assert_eq!(resolver.resolve(ASSEMBLY.urn, None).file, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The assembly and its documents side by side in an ordinary folder
    /// (mitcad#3539): each document is the file that is it, whatever the
    /// names of the others, and the listing finds what the import of each
    /// design finds.
    #[test]
    fn documents_beside_the_design_are_found_by_their_identity() {
        // (Canonical, as the files found in it are named.)
        let dir = std::fs::canonicalize(mitcad_model::testing::unique_temp_dir(
            "references-same-folder",
        ))
        .unwrap();
        let assembly = dir.join(t::file_name(&ASSEMBLY));
        let holder = dir.join(t::file_name(&HOLDER));
        let part = dir.join(t::file_name(&PART));
        // The assembly's and the holder's manifests list the GUIDs of the
        // documents they place too.
        std::fs::write(
            &assembly,
            t::assembly_listing(&[HOLDER.document_guid, PART.document_guid]),
        )
        .unwrap();
        std::fs::write(&holder, t::holder_listing(&[PART.document_guid])).unwrap();
        std::fs::write(&part, t::part_file()).unwrap();
        // Named like the part, another document.
        std::fs::write(
            dir.join("Part v2 copy.f3d"),
            t::other_part_file("5d7c3a10-0000-4000-8000-0000000000ff"),
        )
        .unwrap();

        let listed = list(&assembly.to_string_lossy(), &[], &HashMap::new()).unwrap();
        let docs = listed["documents"].as_array().unwrap();
        assert_eq!(docs.len(), 2, "{listed}");
        for (doc, file) in [(&docs[0], &part), (&docs[1], &holder)] {
            assert_eq!(doc["found"], "beside the design", "{listed}");
            assert_eq!(doc["file"], file.to_string_lossy().as_ref(), "{listed}");
            assert_eq!(doc["note"], Value::Null, "{listed}");
        }
        assert_eq!(docs[0]["name"], "Part");
        assert_eq!(docs[0]["version"], 2);
        assert_eq!(listed["folders"], json!([]), "{listed}");

        // The holder's own import finds the part beside it too, never the
        // assembly being imported around it (whose manifest lists the
        // part's GUID).
        let mut resolver = Resolver::new(&holder, &[], &HashMap::new());
        resolver.set_importing(std::slice::from_ref(&assembly));
        let found = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!(found.file.as_ref(), Some(&part));
        // The design's own file and the designs that place the document are
        // never it: without the part's file it is missing.
        std::fs::rename(&part, dir.join("parked.bin")).unwrap();
        let mut resolver = Resolver::new(&holder, &[], &HashMap::new());
        let found = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!((found.file, found.how, found.note), (None, None, None));
        let mut resolver = Resolver::new(&assembly, &[], &HashMap::new());
        assert_eq!(
            resolver
                .resolve(HOLDER.urn, Some(HOLDER.document_guid))
                .file,
            Some(holder.clone())
        );

        // Another version of the part only: found, with a note.
        let older = dir.join("Part v1.f3d");
        std::fs::rename(dir.join("parked.bin"), &older).unwrap();
        let mut resolver = Resolver::new(&assembly, &[], &HashMap::new());
        let found = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!(found.file.as_ref(), Some(&older));
        assert!(found.note.unwrap().contains("version 1"));

        // The file named for the version wanted before the others.
        std::fs::write(&part, t::part_file()).unwrap();
        let mut resolver = Resolver::new(&assembly, &[], &HashMap::new());
        let found = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!(found.file.as_ref(), Some(&part));
        assert_eq!(found.note, None);

        // Two files that could be it, neither named for the version: none
        // is taken, the document is missing with a note (the application
        // asks for it).
        std::fs::rename(&part, dir.join("Part spare.f3d")).unwrap();
        std::fs::rename(&older, dir.join("Part kept.f3d")).unwrap();
        let mut resolver = Resolver::new(&assembly, &[], &HashMap::new());
        let found = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!(found.file, None);
        assert_eq!(found.how, None);
        assert_eq!(found.note.as_deref(), Some(SEVERAL_BESIDE));
        let listed = list(&assembly.to_string_lossy(), &[], &HashMap::new()).unwrap();
        let docs = listed["documents"].as_array().unwrap();
        assert_eq!(docs[0]["file"], Value::Null, "{listed}");
        assert_eq!(docs[1]["found"], "beside the design", "{listed}");

        // A folder given is searched as before, the design's own folder
        // never twice.
        let mut resolver = Resolver::new(
            &assembly,
            &[dir.to_string_lossy().into_owned()],
            &HashMap::new(),
        );
        let found = resolver.resolve(HOLDER.urn, Some(HOLDER.document_guid));
        assert_eq!(found.how, Some("by its GUID"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn package_documents_are_found_by_its_description_never_the_root() {
        let dir = mitcad_model::testing::unique_temp_dir("references-package");
        let path = dir.join("Package.f3z");
        let labels: Vec<String> = t::PACKAGE_ENTRIES
            .iter()
            .map(|(_, e)| format!("Package.f3z!{}", &e[..8]))
            .collect();
        let (root, holder, part) = (&labels[0], &labels[1], &labels[2]);

        // The package's description gives each URN its design and name.
        std::fs::write(&path, t::package_file(true)).unwrap();
        let mut resolver = Resolver::new(&path, &[], &HashMap::new());
        assert_eq!(resolver.package_root(), Some(root.as_str()));
        for (doc, label) in [(&PART, part), (&HOLDER, holder)] {
            let found = resolver.resolve(doc.urn, Some(doc.document_guid));
            assert_eq!(found.how, Some("package"));
            assert_eq!(found.file.as_deref(), Some(path.as_path()));
            assert_eq!(found.design.as_ref(), Some(label));
            assert_eq!(found.name, Some(t::package_name(doc)));
            assert_eq!(found.note, None);
        }
        // Another version of a document of the package, with a note.
        let other = resolver.resolve("urn:mitcad.test:fs.file:vf.part?version=5", None);
        assert_eq!(other.design.as_ref(), Some(part));
        assert_eq!(other.version, Some(5));
        assert!(other.note.unwrap().contains("version 2"));
        // The listing starts at the root and lists each document once.
        let listed = list(&path.to_string_lossy(), &[], &HashMap::new()).unwrap();
        let docs = listed["documents"].as_array().unwrap();
        assert_eq!(docs.len(), 2, "{listed}");
        assert_eq!(docs[0]["design"], part.as_str());
        assert_eq!(docs[1]["design"], holder.as_str());
        assert_eq!(docs[1]["name"], "Packaged holder");

        // Without the description the manifests' GUIDs tell the designs:
        // the root's and the holder's list the part's GUID too, the part's
        // the fewest.
        std::fs::write(&path, t::package_file(false)).unwrap();
        let mut resolver = Resolver::new(&path, &[], &HashMap::new());
        assert_eq!(resolver.package_root(), None);
        let avoid = [root.clone()];
        let found = resolver.resolve_avoiding(PART.urn, Some(PART.document_guid), &avoid);
        assert_eq!(found.design.as_ref(), Some(part));
        let found = resolver.resolve_avoiding(HOLDER.urn, Some(HOLDER.document_guid), &avoid);
        assert_eq!(found.design.as_ref(), Some(holder));
        let found = resolver.resolve(PART.urn, Some(PART.document_guid));
        assert_eq!(found.design.as_ref(), Some(part));
        // A document the package lacks: only the designs that refer to it
        // list its GUID, and those being imported are never taken for it.
        let avoid = [root.clone(), holder.clone(), part.clone()];
        let found = resolver.resolve_avoiding(PART.urn, Some(PART.document_guid), &avoid);
        assert_eq!(found.file, None);
        let found = resolver.resolve_avoiding(PART.urn, Some(PART.document_guid), &avoid[1..]);
        assert_eq!(found.design.as_ref(), Some(root));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
