// SPDX-License-Identifier: MIT
//! Where the file of a project's linked model is (mitcad#274, mitcad#924):
//! the `import_rvt` command's link search (`core/ffi-imports/src/rvt_import.rs`),
//! here below the bridges, where its tests run (mitcad#4444).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use mitcad_rvt::building::Link;

/// The file of a linked model: one the caller chose for its name
/// (`link_files`, the application's file dialogs), else next to the
/// project (by its name, then by the path the project stores), else in
/// `link_folder`, else in a subfolder of the project's folder (a `Links`
/// folder), in any case. The name and the path come from the file
/// (mitcad#924): only a bare file name is looked for, and a stored path
/// only when it stays below the project's folder (no root, drive or
/// `..`), so a crafted project cannot have files elsewhere read.
pub fn find_link(
    project: &str,
    link: &Link,
    link_files: &BTreeMap<String, String>,
    link_folder: Option<&str>,
) -> Option<PathBuf> {
    let name = link.file.as_deref()?;
    if let Some(given) = link_files.get(name) {
        return Some(PathBuf::from(given)).filter(|p| p.is_file());
    }
    if Path::new(name).file_name() != Some(std::ffi::OsStr::new(name))
        || name.contains(['/', '\\', ':'])
    {
        return None;
    }
    let dir = Path::new(project)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stored = link.path.as_deref().map(|p| p.replace('\\', "/"));
    let mut candidates = vec![dir.join(name)];
    if let Some(stored) = &stored
        && !stored.contains(':')
        && Path::new(stored)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        candidates.push(dir.join(stored));
    }
    if let Some(folder) = link_folder {
        candidates.push(Path::new(folder).join(name));
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| in_subfolders(dir, name))
}

/// A file of this name (in any case) in the folder or in one of its
/// subfolders (a project's `Links` folder), the folder's own first.
fn in_subfolders(dir: &Path, name: &str) -> Option<PathBuf> {
    let wanted = name.to_lowercase();
    let entries = |d: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        v.sort();
        v
    };
    let named = |d: &Path| {
        entries(d).into_iter().find(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.to_lowercase() == wanted)
        })
    };
    named(dir).or_else(|| {
        entries(dir)
            .into_iter()
            .filter(|p| p.is_dir())
            .find_map(|sub| named(&sub))
    })
}

#[cfg(test)]
mod tests {
    //! The link search on files made in the tests (mitcad#924); in the
    //! bridges' crate, where it was first, it never ran (mitcad#4444).
    use super::*;

    /// The search without files or a folder chosen.
    fn find(project: &str, link: &Link) -> Option<PathBuf> {
        find_link(project, link, &BTreeMap::new(), None)
    }

    #[test]
    fn a_linked_model_is_found_in_a_folder_of_the_project_s() {
        // A project's links kept in a folder of their own (`Links`), the
        // name in another case.
        let dir = std::env::temp_dir().join(format!("mitcad-rvt-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Links")).unwrap();
        std::fs::write(dir.join("project.rvt"), b"").unwrap();
        std::fs::write(dir.join("Links").join("Site (1).RVT"), b"").unwrap();
        let link = Link {
            id: 1,
            symbol: None,
            instance_name: String::new(),
            transform: None,
            file: Some("Site (1).rvt".into()),
            path: Some(r"C:\elsewhere\Site (1).rvt".into()),
        };
        let project = dir.join("project.rvt");
        let found = find(&project.display().to_string(), &link);
        assert_eq!(found, Some(dir.join("Links").join("Site (1).RVT")));
        // Next to the project first.
        std::fs::write(dir.join("Site (1).rvt"), b"").unwrap();
        let found = find(&project.display().to_string(), &link);
        assert_eq!(found, Some(dir.join("Site (1).rvt")));
        // Not found anywhere.
        let other = Link {
            file: Some("Other.rvt".into()),
            ..link
        };
        assert_eq!(find(&project.display().to_string(), &other), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_name_from_the_file_stays_in_the_project_s_folder() {
        // mitcad#924: names and stored paths that climb out of the
        // project's folder, or name another place, find nothing although
        // the file is there.
        let dir =
            std::env::temp_dir().join(format!("mitcad-rvt-link-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let project_dir = dir.join("a").join("b");
        std::fs::create_dir_all(project_dir.join("Links")).unwrap();
        std::fs::write(dir.join("x.rvt"), b"").unwrap();
        let project = project_dir.join("project.rvt").display().to_string();
        let link = |file: &str, path: Option<&str>| Link {
            id: 1,
            symbol: None,
            instance_name: String::new(),
            transform: None,
            file: Some(file.into()),
            path: path.map(Into::into),
        };
        let absolute = dir.join("x.rvt").display().to_string();
        for (file, path) in [
            ("../../x.rvt", None),
            (r"..\..\x.rvt", None),
            (absolute.as_str(), None),
            ("x.rvt", Some("../../x.rvt")),
            ("x.rvt", Some(r"..\..\x.rvt")),
            ("x.rvt", Some(absolute.as_str())),
            ("..", None),
        ] {
            assert_eq!(find(&project, &link(file, path)), None, "{file} {path:?}");
        }
        // A stored path below the project's folder is followed.
        std::fs::write(project_dir.join("Links").join("y.rvt"), b"").unwrap();
        assert_eq!(
            find(&project, &link("y.rvt", Some(r"Links\y.rvt"))),
            Some(project_dir.join("Links").join("y.rvt"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file the caller chose for the link's name is taken when it is
    /// there; the link folder is looked in after the project's.
    #[test]
    fn a_chosen_file_and_the_link_folder_are_looked_in() {
        let dir =
            std::env::temp_dir().join(format!("mitcad-rvt-link-chosen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let project_dir = dir.join("project");
        let folder = dir.join("links");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("z.rvt"), b"").unwrap();
        let project = project_dir.join("project.rvt").display().to_string();
        let link = Link {
            id: 1,
            symbol: None,
            instance_name: String::new(),
            transform: None,
            file: Some("z.rvt".into()),
            path: None,
        };
        let folder_text = folder.display().to_string();
        assert_eq!(
            find_link(&project, &link, &BTreeMap::new(), Some(&folder_text)),
            Some(folder.join("z.rvt"))
        );
        let chosen = dir.join("chosen.rvt");
        std::fs::write(&chosen, b"").unwrap();
        let files = BTreeMap::from([("z.rvt".to_owned(), chosen.display().to_string())]);
        assert_eq!(
            find_link(&project, &link, &files, Some(&folder_text)),
            Some(chosen.clone())
        );
        // A chosen file that is not there finds nothing.
        let gone = BTreeMap::from([(
            "z.rvt".to_owned(),
            dir.join("gone.rvt").display().to_string(),
        )]);
        assert_eq!(find_link(&project, &link, &gone, Some(&folder_text)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
