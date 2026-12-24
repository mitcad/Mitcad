// SPDX-License-Identifier: MIT
//! My Library's symbols (mitcad#6225): the symbols of one's own, on this
//! computer for every design. Each is a file of its own in the folder
//! `symbols/` of the user's library folder
//! ([`crate::print_library::user_library`]), beside the thread lists
//! (`threads/`), in the form Export writes a whole library in
//! ([`mitcad_drafting::symbols::LibraryFile`], here with one symbol). A
//! file that cannot be read is passed over and reported; the others load.
//!
//! Writing here is no step of a design's undo: the library belongs to the
//! person, not to the design.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use mitcad_drafting::Symbol;
use mitcad_drafting::symbols::{library_text, read_library};

use crate::document::write_library_file;
use crate::thread_library::valid_id;

/// The folder of symbols in the user's library.
pub const SYMBOLS_DIR: &str = "symbols";
/// The largest file read, a symbol's or a whole library's.
pub const MAX_FILE: u64 = 64 << 20;

/// My Library as its folder holds it.
#[derive(Debug, Clone, Default)]
pub struct MyLibrary {
    /// By name without case.
    pub symbols: Vec<Arc<Symbol>>,
    /// What could not be read, in words.
    pub problems: Vec<String>,
}

/// The folder of My Library's symbols; None where the program has no
/// folder for a library.
pub fn folder() -> Option<PathBuf> {
    crate::print_library::user_library().map(|f| f.join(SYMBOLS_DIR))
}

/// A file as it was last read: its time and size, and what it held.
type Read = (SystemTime, u64, Result<Arc<Symbol>, String>);

/// The files read before, so that a search does not read them again.
static SEEN: LazyLock<Mutex<HashMap<PathBuf, Read>>> = LazyLock::new(Mutex::default);

fn read_file(path: &Path, length: u64) -> Result<Arc<Symbol>, String> {
    if length > MAX_FILE {
        return Err("A symbol of My Library is too large to read.".to_owned());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|_| "A symbol of My Library could not be read.".to_owned())?;
    let mut symbols = read_library(&text)?;
    match (symbols.pop(), symbols.is_empty()) {
        (Some(symbol), true) if valid_id(&symbol.id) => Ok(Arc::new(symbol)),
        _ => Err("A file of My Library's symbols holds no symbol MitCad can read.".to_owned()),
    }
}

/// Reads My Library.
pub fn load() -> MyLibrary {
    let mut out = MyLibrary::default();
    let Some(entries) = folder().and_then(|f| std::fs::read_dir(f).ok()) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|e| e == "json")
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    paths.sort();
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut problems: BTreeSet<String> = BTreeSet::new();
    for path in paths {
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let time = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let known = seen
            .get(&path)
            .filter(|(t, n, _)| *t == time && *n == meta.len())
            .map(|(_, _, r)| r.clone());
        let read = known.unwrap_or_else(|| {
            let read = read_file(&path, meta.len());
            seen.insert(path.clone(), (time, meta.len(), read.clone()));
            read
        });
        match read {
            // The same symbol twice (a file copied by hand): once.
            Ok(symbol) if ids.insert(symbol.id.clone()) => out.symbols.push(symbol),
            Ok(_) => {}
            Err(why) => {
                problems.insert(why);
            }
        }
    }
    out.symbols.sort_by_key(|s| s.name.to_lowercase());
    out.problems = problems.into_iter().collect();
    out
}

fn file_of(id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("The symbol cannot be kept in My Library.".to_owned());
    }
    folder()
        .map(|f| f.join(format!("{id}.json")))
        .ok_or_else(|| "My Library has no folder on this computer.".to_owned())
}

/// Writes a symbol into My Library, in place of the one of its id.
pub fn save(symbol: &Symbol) -> Result<(), String> {
    let path = file_of(&symbol.id)?;
    let text = library_text("", std::slice::from_ref(symbol))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|_| "My Library's folder could not be made.".to_owned())?;
    }
    write_library_file(&path, text.as_bytes())
        .map_err(|_| "The symbol could not be written into My Library.".to_owned())?;
    // Read again next time, also where the file system's times are coarse.
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&path);
    Ok(())
}

/// Takes a symbol out of My Library.
pub fn remove(id: &str) -> Result<(), String> {
    let path = file_of(id)?;
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&path);
    std::fs::remove_file(&path)
        .map_err(|_| "The symbol could not be deleted from My Library.".to_owned())
}

/// Why symbols cannot be a library together: an id twice or not one, a
/// name twice (any case) or none.
pub fn check_symbols(symbols: &[Arc<Symbol>]) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for s in symbols {
        if !valid_id(&s.id) || !ids.insert(s.id.as_str()) {
            return Err("A symbol of the library is not told apart from another.".to_owned());
        }
        if s.name.trim().is_empty() {
            return Err("A symbol needs a name.".to_owned());
        }
        if !names.insert(s.name.to_lowercase()) {
            return Err("The library has a symbol of that name already.".to_owned());
        }
    }
    Ok(())
}
