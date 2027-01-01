// SPDX-License-Identifier: MIT
//! Export Notebook and Import Notebook (mitcad#8137): the pages as a folder of
//! Markdown files, one for each page, with the pictures and the attached files
//! in `files` beside them, and such a folder, also another program's, as
//! pages. See `reference/app-and-agents.md`, "Notebook".
//!
//! The import reads only inside the folder it is given: it follows no
//! symbolic link, takes no address that leads out of the folder, and loads
//! nothing from the web. HTML stays the text it is.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::notebook::{
    MAX_NOTEBOOK_FILE, MAX_NOTEBOOK_PICTURE, MAX_PAGE_TEXT, exported, imported, is_picture,
    keeps_todos, link_texts, rename_links,
};
use mitcad_model::{Comment, Document, ImportedPage, ImportedTodo, NewFile};

/// The folder's file that says what a file's name cannot: the pages' names,
/// folders and components.
const INDEX: &str = "notebook.json";

/// The folder of the pictures and the attached files.
const FILES: &str = "files";

/// The folder of the other components' pages.
const COMPONENTS: &str = "Components";

/// How deep and how many files an import reads.
const MAX_DEPTH: usize = 32;
const MAX_FILES: usize = 20_000;

/// The most an import takes in, 512 MB.
const MAX_IMPORT: usize = 512 << 20;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum NotebookFolderCommand {
        "export_notebook" => Export {
            /// A new or an empty folder.
            path: String,
        },
        "import_notebook" => Import {
            path: String,
            /// Whose Notebook takes the pages the folder does not say it of;
            /// the root's when left out.
            #[serde(default)]
            component: Option<ComponentUid>,
        },
    }
}

/// What the index says of a page.
#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    file: String,
    name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    folder: String,
    /// The component's name; none for the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    component: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    todos_page: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    #[serde(default)]
    pages: Vec<Entry>,
    /// The attached files no page shows.
    #[serde(default)]
    files: Vec<String>,
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: NotebookFolderCommand,
) -> Result<Value, ApiError> {
    match command {
        NotebookFolderCommand::Export { path } => export(doc, Path::new(&path)),
        NotebookFolderCommand::Import { path, component } => import(
            doc,
            Path::new(&path),
            component.unwrap_or(ComponentUid::ROOT),
        ),
    }
}

/// A name as a file or a folder has it on every system.
fn file_name(name: &str) -> String {
    let mut safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    safe.truncate(safe.trim_end_matches([' ', '.']).len());
    let stem = safe.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if safe.is_empty() || safe.starts_with('.') || device {
        safe.insert(0, '_');
    }
    safe.chars().take(120).collect()
}

/// `name` and `extension`, with a number where the folder has the file.
fn free(taken: &mut BTreeSet<String>, folder: &str, name: &str, extension: &str) -> String {
    let path = |n: usize| {
        let number = if n > 1 {
            format!(" {n}")
        } else {
            String::new()
        };
        format!("{folder}{name}{number}{extension}")
    };
    let mut n = 1;
    while !taken.insert(path(n).to_lowercase()) {
        n += 1;
    }
    path(n)
}

fn export<K: Kernel>(doc: &Document<K>, folder: &Path) -> Result<Value, ApiError> {
    let failed = |e: std::io::Error| ApiError(format!("the Notebook was not written: {e}"));
    if folder.exists() {
        let mut inside = fs::read_dir(folder).map_err(failed)?;
        if inside.next().is_some() {
            return Err(ApiError(
                "the folder for the Notebook has files in it: choose a new or an empty one"
                    .to_owned(),
            ));
        }
    }
    let notebook = doc.notebook();
    let mut taken = BTreeSet::from([INDEX.to_owned()]);
    let mut written: Vec<(String, Vec<u8>)> = Vec::new();
    let mut index = Index::default();
    // Pictures and files first: a page's text names them as the design does.
    for file in &notebook.files {
        let bytes = mitcad_model::internal::base64::decode(file.data.base64())
            .map_err(|e| ApiError(format!("{}: {e}", file.name)))?;
        taken.insert(format!("{FILES}/{}", file.name).to_lowercase());
        written.push((format!("{FILES}/{}", file.name), bytes));
        index.files.push(file.name.clone());
    }
    let mut images: BTreeMap<u32, String> = BTreeMap::new();
    for comment in doc.comments() {
        for image in &comment.attachments {
            let (stem, extension) = image.name.rsplit_once('.').unwrap_or((&image.name, "png"));
            let name = free(
                &mut taken,
                &format!("{FILES}/"),
                &file_name(stem),
                &format!(".{extension}"),
            );
            let bytes = image.image.data.bytes().map_err(ApiError)?;
            images.insert(image.id, name[FILES.len() + 1..].to_owned());
            written.push((name, bytes));
        }
    }
    for page in &notebook.pages {
        let component = (!page.component.is_root())
            .then(|| doc.assembly().component(page.component))
            .flatten()
            .map(|c| c.name.clone());
        let mut path = String::new();
        if let Some(name) = &component {
            path.push_str(&format!("{COMPONENTS}/{}/", file_name(name)));
        }
        for part in page.folder.split('/').filter(|p| !p.is_empty()) {
            path.push_str(&file_name(part));
            path.push('/');
        }
        let file = free(&mut taken, &path, &file_name(&page.name), ".md");
        let text = exported(
            &page.text,
            page.has_todos(),
            |id| doc.comments().iter().find(|c| c.id == id).cloned(),
            |comment: &Comment| {
                comment
                    .attachments
                    .iter()
                    .filter_map(|image| images.get(&image.id).cloned())
                    .collect()
            },
        );
        written.push((file.clone(), text.into_bytes()));
        index.pages.push(Entry {
            file,
            name: page.name.clone(),
            folder: page.folder.clone(),
            component,
            todos_page: page.todos,
        });
    }
    let index = serde_json::to_string_pretty(&index).map_err(|e| ApiError(e.to_string()))?;
    written.push((INDEX.to_owned(), index.into_bytes()));
    for (path, bytes) in &written {
        let path = folder.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(failed)?;
        }
        fs::write(&path, bytes).map_err(failed)?;
    }
    Ok(json!({"pages": notebook.pages.len(), "files": written.len() - notebook.pages.len() - 1}))
}

/// The folder an import reads.
struct Folder {
    root: PathBuf,
    /// The files in it by their path from it, with `/`, folders in order.
    files: Vec<String>,
    /// What was not taken, and why: `{"file", "why"}`.
    left: Vec<Value>,
}

impl Folder {
    fn open(path: &Path) -> Result<Self, ApiError> {
        let failed = |e: std::io::Error| ApiError(format!("the folder cannot be read: {e}"));
        let root = fs::canonicalize(path).map_err(failed)?;
        if !root.is_dir() {
            return Err(ApiError("a Notebook is read from a folder".to_owned()));
        }
        let mut folder = Self {
            root,
            files: Vec::new(),
            left: Vec::new(),
        };
        folder.list("", 0).map_err(failed)?;
        Ok(folder)
    }

    fn leave(&mut self, file: &str, why: &str) {
        self.left.push(json!({"file": file, "why": why}));
    }

    fn list(&mut self, inside: &str, depth: usize) -> std::io::Result<()> {
        let mut entries = fs::read_dir(self.root.join(inside))?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            // Other programs' own folders (.obsidian, .git).
            if name.starts_with('.') {
                continue;
            }
            let path = format!("{inside}{name}");
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                self.leave(&path, "it leads out of the folder");
            } else if kind.is_dir() {
                if depth >= MAX_DEPTH {
                    self.leave(&path, "its folder is too deep");
                } else {
                    self.list(&format!("{path}/"), depth + 1)?;
                }
            } else if self.files.len() < MAX_FILES {
                self.files.push(path);
            } else {
                self.leave(&path, "the folder has too many files");
            }
        }
        Ok(())
    }

    /// The file `address` names from a page in `from`, or why there is none.
    /// One that leads out of the folder is refused, whatever is there.
    fn find(&self, from: &str, address: &str) -> Result<String, &'static str> {
        let address = address.replace('\\', "/");
        let mut parts: Vec<&str> = from.split('/').collect();
        parts.pop(); // the page itself
        let out = "it leads out of the folder";
        let path = Path::new(&address);
        if path.is_absolute()
            || address.starts_with('/')
            || path.components().any(|c| matches!(c, Component::Prefix(_)))
            || address.contains(':')
        {
            return Err(out);
        }
        for part in address.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop().ok_or(out)?;
                }
                part => parts.push(part),
            }
        }
        let path = parts.join("/");
        if self.files.contains(&path) {
            return Ok(path);
        }
        Err("it is not in the folder")
    }

    /// The one file of this name anywhere in the folder, as `[[name]]` means
    /// it.
    fn named(&self, name: &str) -> Option<String> {
        let mut found = self
            .files
            .iter()
            .filter(|f| f.rsplit('/').next() == Some(name));
        let first = found.next()?;
        found.next().is_none().then(|| first.clone())
    }

    fn read(&self, file: &str, limit: usize) -> Result<Vec<u8>, String> {
        let path = self.root.join(file);
        // Looked at again: what was listed may have been replaced since.
        let real = fs::canonicalize(&path).map_err(|e| e.to_string())?;
        if !real.starts_with(&self.root) {
            return Err("it leads out of the folder".to_owned());
        }
        let size = fs::metadata(&real).map_err(|e| e.to_string())?.len();
        if size > limit as u64 {
            return Err(format!("it is larger than {} MB", limit >> 20));
        }
        fs::read(&real).map_err(|e| e.to_string())
    }
}

/// The pictures and files the pages bring, under the names they get here.
#[derive(Default)]
struct Brought {
    names: BTreeMap<String, String>,
    files: Vec<NewFile>,
    bytes: usize,
}

impl Brought {
    /// The name a file of the folder has in the design, brought once.
    fn take<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        folder: &mut Folder,
        file: &str,
    ) -> Option<String> {
        if let Some(name) = self.names.get(file) {
            return Some(name.clone());
        }
        let own = file.rsplit('/').next().unwrap_or(file).to_owned();
        let limit = if is_picture(&own) {
            MAX_NOTEBOOK_PICTURE
        } else {
            MAX_NOTEBOOK_FILE
        };
        let bytes = match folder.read(file, limit) {
            Ok(bytes) if self.bytes + bytes.len() <= MAX_IMPORT => bytes,
            Ok(_) => {
                folder.leave(file, "the folder has too much in it");
                return None;
            }
            Err(why) => {
                folder.leave(file, &why);
                return None;
            }
        };
        self.bytes += bytes.len();
        let name = own.replace(['[', ']', '|'], "_");
        let new = NewFile { name, bytes };
        let new = match doc.file_to_keep(new, &self.files) {
            Ok((new, kept)) => {
                self.names.insert(file.to_owned(), new.name.clone());
                if kept {
                    return Some(new.name);
                }
                new
            }
            Err(e) => {
                folder.leave(file, &e.to_string());
                return None;
            }
        };
        let name = new.name.clone();
        self.files.push(new);
        Some(name)
    }
}

/// A page's name from its file's.
fn page_name(file: &str) -> String {
    let own = file.rsplit('/').next().unwrap_or(file);
    let stem = own.rsplit_once('.').map_or(own, |(stem, _)| stem);
    stem.replace(['[', ']', '|'], "_")
}

fn import<K: Kernel>(
    doc: &mut Document<K>,
    path: &Path,
    component: ComponentUid,
) -> Result<Value, ApiError> {
    let mut folder = Folder::open(path)?;
    // (Read only until the pages are ready.)
    let read: &Document<K> = doc;
    let index: Index = folder
        .files
        .iter()
        .any(|f| f == INDEX)
        .then(|| folder.read(INDEX, MAX_PAGE_TEXT).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let is_page = |file: &str| {
        let file = file.to_lowercase();
        file.ends_with(".md") || file.ends_with(".markdown")
    };
    // In the index's order, then those it does not name.
    let listed: BTreeSet<&str> = index.pages.iter().map(|p| p.file.as_str()).collect();
    let files: Vec<String> = index
        .pages
        .iter()
        .map(|p| p.file.clone())
        .filter(|f| folder.files.contains(f) && is_page(f))
        .chain(
            folder
                .files
                .iter()
                .filter(|f| is_page(f) && !listed.contains(f.as_str()))
                .cloned(),
        )
        .collect();
    let entry = |file: &str| index.pages.iter().find(|p| p.file == file);
    // The name each page has, for the links between files.
    let names: BTreeMap<String, String> = files
        .iter()
        .map(|f| {
            let name = entry(f).map_or_else(|| page_name(f), |p| p.name.clone());
            (f.clone(), name)
        })
        .collect();
    let owner = |name: &str| {
        let mut found = read
            .assembly()
            .components
            .iter()
            .filter(|c| c.name == name && !read.assembly().is_linked(c.uid));
        let first = found.next()?;
        found.next().is_none().then_some(first.uid)
    };
    let mut brought = Brought::default();
    let mut pages = Vec::new();
    for file in &files {
        let text = match folder.read(file, MAX_PAGE_TEXT) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
                Err(_) => {
                    folder.leave(file, "it is no text in UTF-8");
                    continue;
                }
            },
            Err(why) => {
                folder.leave(file, &why);
                continue;
            }
        };
        let todos = keeps_todos(&text);
        let (text, said) = imported(&text, todos, |address| match folder.find(file, address) {
            Ok(found) => match names.get(&found) {
                Some(page) => Some(page.clone()),
                None => brought.take(read, &mut folder, &found),
            },
            Err(why) => {
                folder.leave(address, why);
                None
            }
        });
        // `[[a.png]]` as MitCad and others write a file beside the pages.
        let mut renamed = BTreeMap::new();
        for (i, link) in link_texts(&text).iter().enumerate() {
            let name = link.name(&text).to_owned();
            let own = name.rsplit('/').next().unwrap_or(&name);
            let Some(found) = folder.named(own).filter(|f| !is_page(f) && f != INDEX) else {
                continue;
            };
            if let Some(kept) = brought.take(read, &mut folder, &found)
                && kept != name
            {
                renamed.insert(i, kept);
            }
        }
        let text = rename_links(&text, |i| renamed.get(&i).cloned());
        let said = said
            .into_iter()
            .map(|todo| ImportedTodo {
                images: todo
                    .images
                    .iter()
                    .filter_map(|name| {
                        let found = folder.named(name)?;
                        match folder.read(&found, MAX_NOTEBOOK_PICTURE) {
                            Ok(bytes) => Some(NewFile {
                                name: name.clone(),
                                bytes,
                            }),
                            Err(why) => {
                                folder.leave(&found, &why);
                                None
                            }
                        }
                    })
                    .collect(),
                replies: todo.replies,
                resolution: todo.resolution,
            })
            .collect();
        let known = entry(file);
        let named = known.and_then(|p| p.component.as_deref());
        let found = named.and_then(owner);
        let own = match named {
            // A component this design has not: its pages stay together.
            Some(name) if found.is_none() => name.replace('/', "_"),
            _ => String::new(),
        };
        let inside = match known {
            Some(page) => page.folder.clone(),
            None => file
                .rsplit_once('/')
                .map(|(folder, _)| folder.to_owned())
                .unwrap_or_default(),
        };
        let parts: Vec<&str> = [own.as_str(), inside.as_str()]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        pages.push(ImportedPage {
            name: names[file].clone(),
            component: found.unwrap_or(component),
            folder: parts.join("/").replace(['[', ']', '|'], "_"),
            todos_page: known.is_some_and(|p| p.todos_page),
            text,
            todos: said,
        });
    }
    for name in &index.files {
        let file = format!("{FILES}/{name}");
        if folder.files.contains(&file) {
            brought.take(read, &mut folder, &file);
        }
    }
    if pages.is_empty() {
        return Err(ApiError("the folder has no pages (.md files)".to_owned()));
    }
    let ids = doc.import_pages(&pages, &brought.files)?;
    Ok(json!({"pages": ids, "files": brought.files.len(), "left_out": folder.left}))
}
