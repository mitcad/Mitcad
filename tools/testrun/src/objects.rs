// SPDX-License-Identifier: MIT
//! The program and the libraries of a core dump as gdb loads them
//! (mitcad#6809, README.md "The memory of a crash's backtrace"): what each
//! costs gdb (`weigh`), and a folder tree in which gdb finds a large
//! library's copy without debug information in the library's place (`Tree`).

use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::crash::{read_at, u16_at, u32_at, u64_at};

/// The sizes of an ELF file's sections that gdb reads, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    /// `.debug_info`, which gdb indexes before its first frame.
    pub debug_info: u64,
    /// `.symtab` and `.strtab`: gdb holds every symbol by its name.
    pub symbols: u64,
    /// Every `.debug_*` section: what a copy without them leaves out.
    pub debug: u64,
}

impl Weight {
    fn and(self, other: Weight) -> Weight {
        Weight {
            debug_info: self.debug_info + other.debug_info,
            symbols: self.symbols + other.symbols,
            debug: self.debug + other.debug,
        }
    }
}

/// The weight of an ELF file (64-bit, little-endian); nothing when it is no
/// such file.
pub fn weigh(path: &Path) -> Weight {
    let read = || -> Option<Weight> {
        let mut file = File::open(path).ok()?;
        let mut header = [0u8; 64];
        file.read_exact(&mut header).ok()?;
        if &header[..4] != b"\x7fELF" || header[4] != 2 || header[5] != 1 {
            return None;
        }
        let at = u64_at(&header, 40)?;
        let size = u64::from(u16_at(&header, 58)?);
        let names = u64::from(u16_at(&header, 62)?);
        let mut section = |n: u64| -> Option<(usize, u64, u64)> {
            let mut entry = [0u8; 64];
            read_at(&mut file, at.checked_add(n * size)?, &mut entry)?;
            Some((
                usize::try_from(u32_at(&entry, 0)?).ok()?,
                u64_at(&entry, 24)?,
                u64_at(&entry, 32)?,
            ))
        };
        let (_, names_at, names_size) = section(names)?;
        let sections: Vec<_> = (0..u64::from(u16_at(&header, 60)?))
            .map_while(&mut section)
            .collect();
        let mut text = vec![0u8; usize::try_from(names_size.min(1 << 20)).ok()?];
        read_at(&mut file, names_at, &mut text)?;
        let mut weight = Weight::default();
        for (name, _, size) in sections {
            let name = text.get(name..).unwrap_or_default();
            let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
            if name == b".debug_info" {
                weight.debug_info += size;
            }
            if name.starts_with(b".debug_") {
                weight.debug += size;
            }
            if name == b".symtab" || name == b".strtab" {
                weight.symbols += size;
            }
        }
        Some(weight)
    };
    read().unwrap_or_default()
}

/// A file of the crashed process, by its path without links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub path: PathBuf,
    pub weight: Weight,
}

/// The program and the files its dump says were mapped (`crash::Notes`),
/// each once, those that are still there.
pub fn loaded(program: Option<&Path>, files: &[String]) -> Vec<Object> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    program
        .into_iter()
        .chain(files.iter().map(Path::new))
        .filter(|path| path.is_absolute())
        .filter_map(|path| fs::canonicalize(path).ok())
        .filter(|path| path.is_file() && seen.insert(path.clone()))
        .map(|path| Object {
            weight: weigh(&path),
            path,
        })
        .collect()
}

/// What these weigh together.
pub fn weight_of<'a>(objects: impl IntoIterator<Item = &'a Object>) -> Weight {
    objects
        .into_iter()
        .fold(Weight::default(), |sum, object| sum.and(object.weight))
}

/// A folder that gdb takes for the root of the file system (`set sysroot`):
/// every file of the dump at its own path, as a link to it, or to its copy
/// when it has one. gdb gives no other way to read one library from another
/// place: its search path is asked only for libraries it did not find, and
/// gdb 17 does not find them there either. Removed when it goes.
#[derive(Debug)]
pub struct Tree {
    root: PathBuf,
}

impl Tree {
    /// `files` without links in their paths (`loaded`), `copies` each of a
    /// file and its copy. `root` is made; the folder it is in is not.
    pub fn make(root: &Path, files: &[PathBuf], copies: &[(PathBuf, PathBuf)]) -> io::Result<Tree> {
        let root = std::path::absolute(root)?;
        fs::create_dir(&root)?;
        let tree = Tree { root };
        let mut places = Vec::new();
        for file in files {
            let copy = copies.iter().find(|(of, _)| of == file);
            places.push(match copy {
                Some((_, copy)) => (file, fs::canonicalize(copy)?),
                None => (file, file.clone()),
            });
        }
        let dirs: BTreeSet<&Path> = files.iter().flat_map(|f| f.ancestors().skip(1)).collect();
        for dir in &dirs {
            fs::create_dir_all(tree.at(dir))?;
        }
        for (file, from) in &places {
            link(from, &tree.at(file))?;
        }
        // The loader names a library as it found it (`libx.so.8`, `/lib/...`),
        // the dump as the kernel mapped it (`libx.so.8.0.1`, `/usr/lib/...`):
        // the links of these folders that lead to one of the files or folders.
        for dir in &dirs {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                if !entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
                    continue;
                }
                let path = entry.path();
                let Ok(to) = fs::canonicalize(&path) else {
                    continue;
                };
                let to = if dirs.contains(to.as_path()) {
                    tree.at(&to)
                } else if let Some((_, from)) = places.iter().find(|(file, _)| **file == to) {
                    from.clone()
                } else if to.is_dir() {
                    to
                } else {
                    continue;
                };
                link(&to, &tree.at(&path))?;
            }
        }
        Ok(tree)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The place of `path` in the tree.
    fn at(&self, path: &Path) -> PathBuf {
        self.root.join(path.strip_prefix("/").unwrap_or(path))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        // Its links go, not what they lead to.
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

/// gdb reads crashes on Linux alone.
#[cfg(not(unix))]
fn link(_to: &Path, _at: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    /// An ELF file that is only its section table, with sections of these
    /// names and sizes.
    pub(crate) fn elf(sections: &[(&str, u64)]) -> Vec<u8> {
        let mut names = b"\0.shstrtab\0".to_vec();
        let mut entries: Vec<(usize, u64, u64)> = Vec::new();
        for (name, size) in sections {
            entries.push((names.len(), 0, *size));
            names.extend_from_slice(name.as_bytes());
            names.push(0);
        }
        let table = 64 + names.len() as u64;
        entries.insert(0, (0, 0, 0));
        entries.insert(1, (1, 64, names.len() as u64));
        let mut file = vec![0u8; 64];
        file[..6].copy_from_slice(b"\x7fELF\x02\x01");
        file[40..48].copy_from_slice(&table.to_le_bytes());
        file[58..60].copy_from_slice(&64u16.to_le_bytes());
        file[60..62].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        file[62..64].copy_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&names);
        for (name, at, len) in entries {
            let mut entry = [0u8; 64];
            entry[..4].copy_from_slice(&(name as u32).to_le_bytes());
            entry[24..32].copy_from_slice(&at.to_le_bytes());
            entry[32..40].copy_from_slice(&len.to_le_bytes());
            file.extend_from_slice(&entry);
        }
        file
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mitcad-testrun-objects-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::canonicalize(dir).unwrap()
    }

    #[test]
    fn a_files_debug_information_and_symbols_are_weighed() {
        let dir = dir("weigh");
        let file = dir.join("library");
        let sections = [
            (".text", 200 * MIB),
            (".debug_info", 164 * MIB),
            (".debug_line", 170 * MIB),
            (".symtab", 34 * MIB),
            (".strtab", 267 * MIB),
        ];
        fs::write(&file, elf(&sections)).unwrap();
        assert_eq!(
            weigh(&file),
            Weight {
                debug_info: 164 * MIB,
                symbols: 301 * MIB,
                debug: 334 * MIB
            }
        );
        fs::write(&file, "#!/bin/sh\n").unwrap();
        assert_eq!(weigh(&file), Weight::default());
        assert_eq!(weigh(&dir.join("none")), Weight::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_dumps_files_are_loaded_once_and_by_their_own_paths() {
        let dir = dir("loaded");
        let (program, library) = (dir.join("program"), dir.join("libx.so.8.0.1"));
        fs::write(&program, "p").unwrap();
        fs::write(&library, elf(&[(".debug_info", 5)])).unwrap();
        link(&library, &dir.join("libx.so.8")).unwrap();
        let name = |file: &str| dir.join(file).to_string_lossy().into_owned();
        let files = [
            name("program"),
            name("libx.so.8.0.1"),
            name("libx.so.8.0.1"),
            name("libx.so.8"),
            name("gone.so"),
            "relative".to_owned(),
            dir.to_string_lossy().into_owned(),
        ];
        let found = loaded(Some(&program), &files);
        let paths: Vec<&Path> = found.iter().map(|o| o.path.as_path()).collect();
        assert_eq!(paths, [program.as_path(), library.as_path()]);
        assert_eq!(found[1].weight.debug_info, 5);
        let _ = fs::remove_dir_all(&dir);
    }

    /// What the loader named: the library through a link beside it, and
    /// through a folder that is a link; both lead to its copy.
    #[cfg(unix)]
    #[test]
    fn gdb_finds_a_librarys_copy_under_every_name_of_it() {
        let dir = dir("tree");
        for folder in ["bin", "usr/lib", "marks"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let program = dir.join("bin/program");
        let large = dir.join("usr/lib/libx.so.8.0.1");
        let small = dir.join("usr/lib/liby.so");
        for file in [&program, &large, &small, &dir.join("usr/lib/other.so.1")] {
            fs::write(file, "the file itself").unwrap();
        }
        let copy = dir.join("marks/libx.so.8.0.1.nodebug");
        fs::write(&copy, "the copy").unwrap();
        link(Path::new("libx.so.8.0.1"), &dir.join("usr/lib/libx.so.8")).unwrap();
        link(Path::new("other.so.1"), &dir.join("usr/lib/other.so")).unwrap();
        link(Path::new("nowhere"), &dir.join("usr/lib/broken.so")).unwrap();
        link(Path::new("usr/lib"), &dir.join("lib")).unwrap();
        let files = [program.clone(), large.clone(), small.clone()];
        let copies = [(large.clone(), copy.clone())];
        let tree = Tree::make(&dir.join("marks/tree"), &files, &copies).unwrap();
        let read = |name: &str| fs::read_to_string(tree.at(&dir.join(name)));
        for name in [
            "usr/lib/libx.so.8.0.1",
            "usr/lib/libx.so.8",
            "lib/libx.so.8",
            "bin/../usr/lib/libx.so.8",
        ] {
            assert_eq!(read(name).unwrap(), "the copy", "{name}");
        }
        for name in ["bin/program", "usr/lib/liby.so", "lib/liby.so"] {
            assert_eq!(read(name).unwrap(), "the file itself", "{name}");
        }
        // No links of files the process did not map.
        assert!(read("usr/lib/other.so").is_err());
        // It goes with its links alone.
        let root = tree.root().to_owned();
        drop(tree);
        assert!(!root.exists());
        assert_eq!(fs::read_to_string(&copy).unwrap(), "the copy");
        assert_eq!(fs::read_to_string(&large).unwrap(), "the file itself");
        // An ended check's folder is not made again.
        let ended = dir.join("ended/tree");
        assert!(Tree::make(&ended, &files, &copies).is_err());
        assert!(!dir.join("ended").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
