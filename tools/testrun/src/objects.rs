// SPDX-License-Identifier: MIT
//! The program and the libraries of a core dump as gdb loads them
//! (mitcad#6809, README.md "The memory of a crash's backtrace"): what each
//! costs gdb (`weigh`), a large one's copy without debug information
//! (`copy_without_debug`), and a folder tree in which gdb finds a library's
//! copy in the library's place (`Tree`).

use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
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

/// A section of an ELF file.
struct Section {
    name: Vec<u8>,
    kind: u32,
    flags: u64,
    at: u64,
    size: u64,
    /// The place of its header, `SECTION_HEADER` bytes.
    header: u64,
}

const SECTION_HEADER: usize = 64;
/// The kind of a section without bytes in the file (`SHT_NOBITS`).
const NO_BITS: u32 = 8;
/// The flag of a section that the process has in its memory (`SHF_ALLOC`).
const LOADED: u64 = 2;

impl Section {
    /// Debug information that nothing but a debugger reads.
    fn is_debug(&self) -> bool {
        let named = self.name.starts_with(b".debug_")
            || self.name.starts_with(b".zdebug_")
            || self.name == b".gdb_index";
        named && self.kind != NO_BITS && self.flags & LOADED == 0
    }
}

/// The sections of an ELF file (64-bit, little-endian), None when it is no
/// such file.
fn sections(file: &mut File) -> Option<Vec<Section>> {
    let mut header = [0u8; 64];
    read_at(file, 0, &mut header)?;
    if &header[..4] != b"\x7fELF" || header[4] != 2 || header[5] != 1 {
        return None;
    }
    let at = u64_at(&header, 40)?;
    let size = u64::from(u16_at(&header, 58)?);
    let count = u64::from(u16_at(&header, 60)?);
    let names = u64::from(u16_at(&header, 62)?);
    // The section and where its name starts.
    let mut section = |n: u64| -> Option<(usize, Section)> {
        let header = at.checked_add(n * size)?;
        let mut entry = [0u8; SECTION_HEADER];
        read_at(file, header, &mut entry)?;
        let name = usize::try_from(u32_at(&entry, 0)?).ok()?;
        let section = Section {
            name: Vec::new(),
            kind: u32_at(&entry, 4)?,
            flags: u64_at(&entry, 8)?,
            at: u64_at(&entry, 24)?,
            size: u64_at(&entry, 32)?,
            header,
        };
        Some((name, section))
    };
    let (_, names) = section(names)?;
    let found: Vec<_> = (0..count).map_while(&mut section).collect();
    let mut text = vec![0u8; usize::try_from(names.size.min(1 << 20)).ok()?];
    read_at(file, names.at, &mut text)?;
    let named = found.into_iter().map(|(start, section)| {
        let name = text.get(start..).unwrap_or_default();
        let name = name.split(|&b| b == 0).next().unwrap_or_default().to_vec();
        Section { name, ..section }
    });
    Some(named.collect())
}

/// The weight of an ELF file (64-bit, little-endian); nothing when it is no
/// such file.
pub fn weigh(path: &Path) -> Weight {
    let found = File::open(path).ok().and_then(|mut f| sections(&mut f));
    let mut weight = Weight::default();
    for section in found.unwrap_or_default() {
        if section.name == b".debug_info" {
            weight.debug_info += section.size;
        }
        if section.name.starts_with(b".debug_") {
            weight.debug += section.size;
        }
        if section.name == b".symtab" || section.name == b".strtab" {
            weight.symbols += section.size;
        }
    }
    weight
}

/// What a copy leaves out it leaves out in whole blocks of this size: a
/// multiple of a file system's own, so that the copy can share the rest of
/// the file's blocks.
const BLOCK: u64 = 1 << 20;
/// How much is copied between two questions whether to go on.
const STEP: u64 = 64 * BLOCK;

/// Copies the ELF file `from` to `to` without its debug information
/// (mitcad#7765): everything else at its own place, the debug sections as
/// holes and their headers cleared, which a reader of the file takes for
/// unused ones. The system copies the ranges itself (`io::copy` between two
/// files): where the file system shares blocks, nothing is read or written,
/// and on a file server nothing comes over the network. Err when `go_on` says
/// no.
pub fn copy_without_debug(from: &Path, to: &Path, go_on: impl Fn() -> bool) -> io::Result<()> {
    let mut source = File::open(from)?;
    let len = source.metadata()?.len();
    let mut debug: Vec<Section> = sections(&mut source)
        .ok_or_else(|| io::Error::other("its sections cannot be read"))?
        .into_iter()
        .filter(Section::is_debug)
        .filter(|s| s.at.checked_add(s.size).is_some_and(|end| end <= len))
        .collect();
    debug.sort_by_key(|section| section.at);
    // The ranges to copy: between the whole blocks inside a debug section.
    let mut kept = Vec::new();
    let mut at = 0;
    for section in &debug {
        let start = section.at.next_multiple_of(BLOCK);
        let end = (section.at + section.size) / BLOCK * BLOCK;
        if start < end {
            kept.push((at, start));
            at = end;
        }
    }
    kept.push((at, len));
    // In their order, and nothing before them: a file system that shares
    // blocks takes their size from the first.
    let mut copy = File::create(to)?;
    for (start, end) in kept {
        let mut at = start;
        while at < end {
            if !go_on() {
                return Err(io::Error::other("stopped before its end"));
            }
            let step = STEP.min(end - at);
            source.seek(SeekFrom::Start(at))?;
            copy.seek(SeekFrom::Start(at))?;
            if io::copy(&mut (&source).take(step), &mut copy)? != step {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            at += step;
        }
    }
    copy.set_len(len)?;
    for section in &debug {
        copy.seek(SeekFrom::Start(section.header))?;
        copy.write_all(&[0; SECTION_HEADER])?;
    }
    Ok(())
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

    /// gdb reads the symbols and the unwind tables of the copy as the
    /// file's own, and no debug information.
    #[test]
    fn a_copy_leaves_out_the_debug_information_alone() {
        let dir = dir("copy");
        let (file, copy) = (dir.join("library"), dir.join("copy"));
        let sizes = [
            (".text", 3 * MIB / 2),
            (".debug_info", 3 * MIB),
            (".debug_line", 2 * MIB + 7),
            (".strtab", MIB + 5),
        ];
        // Each section's bytes behind the table, one value a section.
        let mut bytes = elf(&sizes);
        let table = u64_at(&bytes, 40).unwrap() as usize;
        let mut places = Vec::new();
        for (n, (_, size)) in sizes.iter().enumerate() {
            let at = bytes.len();
            let header = table + (n + 2) * SECTION_HEADER;
            bytes[header + 24..header + 32].copy_from_slice(&(at as u64).to_le_bytes());
            bytes.resize(at + *size as usize, n as u8 + 1);
            places.push(at..bytes.len());
        }
        fs::write(&file, &bytes).unwrap();
        copy_without_debug(&file, &copy, || true).unwrap();
        let copied = fs::read(&copy).unwrap();
        assert_eq!(copied.len(), bytes.len());
        for kept in [&places[0], &places[3]] {
            assert!(copied[kept.clone()] == bytes[kept.clone()], "{kept:?}");
        }
        // The whole blocks inside the two debug sections are left out.
        let left = copied[places[1].start..places[2].end].iter();
        assert!(left.filter(|&&b| b == 0).count() as u64 >= 3 * MIB);
        let weight = weigh(&copy);
        assert_eq!((weight.debug, weight.symbols), (0, MIB + 5));
        assert!(fs::read(&file).unwrap() == bytes);
        // The test that crashed ends: so does its copy.
        assert!(copy_without_debug(&file, &copy, || false).is_err());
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
