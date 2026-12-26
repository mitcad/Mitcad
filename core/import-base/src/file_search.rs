// SPDX-License-Identifier: MIT
//! Where the files an assembly refers to are now, for the `.iam` and the
//! `.sldasm` import (mitcad#6464: the two searched differently, and the
//! `.sldasm` import took the first of several files with one name).
//!
//! - [`relative_place`]: where a file is when it moved together with its
//!   assembly, also in a folder beside the assembly's own.
//! - [`FolderSearch`]: the files under the folders searched, by name.
//! - [`most_alike`]: which of several files with one name is meant: the
//!   one whose path ends most like the saved path.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// The most files and folders looked at under one folder searched.
pub const MAX_INDEXED: usize = 500_000;

/// A saved path's parts (either separator), without empty ones.
pub fn path_parts(saved: &str) -> Vec<&str> {
    saved.split(['\\', '/']).filter(|p| !p.is_empty()).collect()
}

/// A path without `.` and `..`, taken away lexically (without following
/// links, so that a Windows path keeps its form).
pub fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            // (A step up at the start has nothing before it to take away.)
            Component::ParentDir => {
                if out.ends_with("..") || !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Where the file saved as `saved` is when it and the assembly saved as
/// `assembly_saved`, now in the folder `here`, were moved together: the
/// steps from the assembly's saved folder to the file, up (`..`) and down,
/// taken from `here`. None when the two saved paths share no folder.
pub fn relative_place(saved: &str, assembly_saved: &str, here: &Path) -> Option<PathBuf> {
    let saved = path_parts(saved);
    let own = path_parts(assembly_saved);
    let folder = &own[..own.len().saturating_sub(1)];
    let common = folder
        .iter()
        .zip(&saved)
        .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
        .count();
    if common == 0 || common >= saved.len() {
        return None;
    }
    let mut place = here.to_path_buf();
    for _ in common..folder.len() {
        place.push("..");
    }
    place.extend(&saved[common..]);
    Some(place)
}

/// How many of the last parts of `path` are those of the saved path,
/// without case (the file's name is one of them).
pub fn common_tail(saved: &str, path: &Path) -> usize {
    path_parts(saved)
        .iter()
        .rev()
        .zip(path.iter().rev())
        .take_while(|(a, b)| a.to_lowercase() == b.to_string_lossy().to_lowercase())
        .count()
}

/// Of several files with the saved one's name, the one whose path ends
/// most like the saved path; of equals the one in the fewest folders, then
/// the first by its path.
pub fn most_alike<'p>(saved: &str, paths: &'p [PathBuf]) -> Option<&'p PathBuf> {
    paths
        .iter()
        .min_by_key(|p| (Reverse(common_tail(saved, p)), p.components().count(), *p))
}

/// The files with some extensions under one folder searched, by
/// lower-case name.
type Names = HashMap<String, Vec<PathBuf>>;

/// The files under some folders, found by name whatever its case. The
/// folders are walked once, when a file is first asked for: hidden files
/// and folders are left out, links to folders are not followed, and a
/// folder that an earlier one's tree holds is that one's.
#[derive(Debug, Default)]
pub struct FolderSearch {
    roots: Vec<PathBuf>,
    extensions: &'static [&'static str],
    names: Option<Vec<Names>>,
}

impl FolderSearch {
    /// A search of `roots` in order for files with one of `extensions`
    /// (lower case, without the dot).
    pub fn new(roots: Vec<PathBuf>, extensions: &'static [&'static str]) -> Self {
        Self {
            roots,
            extensions,
            names: None,
        }
    }

    /// The folder searched numbered `root`.
    pub fn root(&self, root: usize) -> Option<&Path> {
        self.roots.get(root).map(PathBuf::as_path)
    }

    /// The files named `name`: each folder searched that has any (its
    /// number, the first 0) with its files, in the folders' order.
    pub fn named(&mut self, name: &str) -> Vec<(usize, Vec<PathBuf>)> {
        let (roots, extensions) = (&self.roots, self.extensions);
        let names = self.names.get_or_insert_with(|| {
            let mut visited = HashSet::new();
            roots
                .iter()
                .map(|root| walk(root, extensions, &mut visited))
                .collect()
        });
        let name = name.to_lowercase();
        names
            .iter()
            .enumerate()
            .filter_map(|(root, names)| names.get(&name).map(|paths| (root, paths.clone())))
            .collect()
    }
}

/// The files under `root`, by name; `visited`: the folders walked so far.
fn walk(root: &Path, extensions: &[&str], visited: &mut HashSet<PathBuf>) -> Names {
    let mut names = Names::new();
    let mut seen = 0usize;
    let mut todo = vec![root.to_path_buf()];
    'folders: while let Some(folder) = todo.pop() {
        // (The folder of an assembly named without one.)
        let at = if folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            folder.as_path()
        };
        let Ok(canonical) = at.canonicalize() else {
            continue;
        };
        if !visited.insert(canonical) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(at) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_INDEXED {
                break 'folders;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') {
                continue;
            }
            let path = folder.join(entry.file_name());
            match entry.file_type() {
                Ok(t) if t.is_dir() => todo.push(path),
                Ok(_)
                    if name
                        .rsplit_once('.')
                        .is_some_and(|(_, e)| extensions.contains(&e))
                        && path.is_file() =>
                {
                    names.entry(name).or_default().push(path);
                }
                _ => {}
            }
        }
    }
    for paths in names.values_mut() {
        paths.sort();
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::testing::{remove_temp, unique_temp_dir};

    const SAVED: &str = r"C:\design\machine\parts\Bracket.sldprt";

    fn put(folder: &Path, file: &str) -> PathBuf {
        let path = file.split('/').fold(folder.to_path_buf(), |p, s| p.join(s));
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(&path, file).expect("the file is written");
        path
    }

    /// A part in a folder beside the sub-assembly's own is found by the
    /// steps between the two as they were saved.
    #[test]
    fn a_file_beside_the_assembly_s_folder_is_reached_by_going_up() {
        let here = Path::new("moved").join("sub");
        assert_eq!(
            relative_place(SAVED, r"C:\design\machine\sub\Frame.SLDASM", &here),
            Some(here.join("..").join("parts").join("Bracket.sldprt"))
        );
        // Below the assembly's folder, and in it.
        assert_eq!(
            relative_place(SAVED, r"c:\Design\machine\Machine.SLDASM", &here),
            Some(here.join("parts").join("Bracket.sldprt"))
        );
        assert_eq!(
            relative_place(SAVED, r"C:\design\machine\parts\Pair.SLDASM", &here),
            Some(here.join("Bracket.sldprt"))
        );
        // Nothing shared, or no saved folder.
        assert_eq!(relative_place(SAVED, r"D:\other\Top.SLDASM", &here), None);
        assert_eq!(relative_place(SAVED, "Top.SLDASM", &here), None);
        assert_eq!(relative_place(SAVED, "", &here), None);
    }

    /// Steps up are taken away with the folder before them; those at the
    /// start of a path stay, all of them.
    #[test]
    fn a_path_without_its_steps_up() {
        let path = |p: &str| p.split('/').collect::<PathBuf>();
        for (given, plain) in [
            (
                "moved/sub/../parts/./Bracket.sldprt",
                "moved/parts/Bracket.sldprt",
            ),
            (
                "../../moved/sub/../Bracket.sldprt",
                "../../moved/Bracket.sldprt",
            ),
            ("sub/../../Bracket.sldprt", "../Bracket.sldprt"),
        ] {
            assert_eq!(normalized(&path(given)), path(plain), "{given}");
        }
    }

    /// Of several files with one name the one whose folders are most like
    /// the saved path's is meant, whatever the order they are found in.
    #[test]
    fn the_file_whose_path_ends_most_like_the_saved_one() {
        let path = |p: &str| p.split('/').collect::<PathBuf>();
        let versions = path("project/versions/Bracket.sldprt");
        let parts = path("project/new/Parts/bracket.SLDPRT");
        assert_eq!(common_tail(SAVED, &versions), 1);
        assert_eq!(common_tail(SAVED, &parts), 2);
        for paths in [
            [versions.clone(), parts.clone()],
            [parts.clone(), versions.clone()],
        ] {
            assert_eq!(most_alike(SAVED, &paths), Some(&parts));
        }
        // Equally alike: the fewest folders, then the first by its path.
        let (deep, a, b) = (
            path("project/a/b/Bracket.sldprt"),
            path("project/old/Bracket.sldprt"),
            path("project/versions/Bracket.sldprt"),
        );
        assert_eq!(most_alike(SAVED, &[deep, b, a.clone()]), Some(&a));
        assert_eq!(most_alike(SAVED, &[]), None);
    }

    /// Every file of a name is found, whatever its case, in the order of
    /// the folders searched; hidden folders and other kinds of files are
    /// left out, and a folder inside an earlier one is walked once.
    #[test]
    fn files_are_found_by_name_under_the_folders() {
        let dir = unique_temp_dir("file-search");
        let one = put(&dir, "project/parts/Bracket.sldprt");
        let two = put(&dir, "project/versions/BRACKET.SLDPRT");
        put(&dir, "project/.trash/Bracket.sldprt");
        put(&dir, "project/parts/Bracket.txt");
        let library = put(&dir, "library/Bracket.sldprt");
        let mut search = FolderSearch::new(
            vec![
                dir.join("project"),
                dir.join("project").join("parts"),
                dir.join("library"),
            ],
            &["sldprt", "sldasm"],
        );
        assert_eq!(
            search.named("bracket.SLDPRT"),
            [(0, vec![one, two]), (2, vec![library])]
        );
        assert!(search.named("Bracket.txt").is_empty());
        assert_eq!(search.root(2), Some(dir.join("library").as_path()));
        remove_temp(&dir);
    }

    /// A link to a parent folder is not walked again and again, nor do the
    /// folders beside the one searched come in through it.
    #[cfg(unix)]
    #[test]
    fn a_link_to_a_parent_folder_is_not_followed() {
        let dir = unique_temp_dir("file-search-link");
        let part = put(&dir, "project/parts/Bracket.sldprt");
        put(&dir, "another/Bracket.sldprt");
        std::os::unix::fs::symlink(&dir, dir.join("project").join("up")).expect("the link");
        let mut search = FolderSearch::new(vec![dir.join("project")], &["sldprt"]);
        assert_eq!(search.named("Bracket.sldprt"), [(0, vec![part])]);
        remove_temp(&dir);
    }
}
