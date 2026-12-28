// SPDX-License-Identifier: MIT
//! Export on Save (mitcad#7241): a design writes its STEP, STL or 3MF file
//! on each save, so that the file for the printer, the shop or the partner
//! is never older than the design. Off by default.
//!
//! The design keeps which formats are written, each with the options of
//! `export`, and where: beside the design, in a folder inside the design's
//! own folder or its project (relative to it, so that it goes with the
//! design to other computers), or in "a folder of the computer". Such a
//! folder is never in the design file: a design from somebody else says
//! only that one is to be chosen, so it cannot write outside its own folder
//! before the user of this computer chose where ([`export_folder`]).
//!
//! Setting it is an undo step that recomputes nothing. What is written and
//! how is in `mitcad-model-api`'s `export_on_save.rs`; here are what tells
//! whether a file would come out otherwise ([`Document::export_signature`])
//! and the copy that is exported on another thread
//! ([`Document::fork_for_export`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Document, ModelError, invalid};
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Kernel, KernelError};
use crate::print_profile::print_set_of;
use crate::sha256::Hasher;

/// The formats a save can write, as `export` names them, in the order they
/// are shown and written.
pub const EXPORT_ON_SAVE_FORMATS: [&str; 3] = ["step", "stl", "3mf"];

/// What a save writes besides the design.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExportOnSave {
    /// The formats written, each with its options of `export`; a format or
    /// an option this MitCad does not know is kept and not written.
    #[serde(default)]
    pub formats: BTreeMap<String, Map<String, Value>>,
    #[serde(default)]
    pub folder: ExportFolder,
}

/// Where the files go, as the design keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "in", rename_all = "snake_case")]
pub enum ExportFolder {
    /// Beside the design file.
    #[default]
    Beside,
    /// A folder inside the design's own folder, with `/` between names.
    Design { path: String },
    /// A folder of the design's project; empty: the project's own folder.
    Project { path: String },
    /// A folder each computer keeps for itself.
    Computer,
}

/// Why [`export_folder`] gives no folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFolderProblem {
    /// The design asks for a folder of this computer, and none was chosen.
    NotChosen,
    /// The folder is in the design's project, and the design is in none.
    NoProject,
    /// The folder kept in the design leads out of the design's folder or
    /// its project.
    Outside,
    /// The folder is not there.
    Missing,
    /// The folder kept in the design could not be made.
    NotMade,
}

impl ExportFolderProblem {
    /// Its name in the answers.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotChosen => "folder_not_chosen",
            Self::NoProject => "no_project",
            Self::Outside => "folder_outside",
            Self::Missing => "folder_missing",
            Self::NotMade => "folder_not_made",
        }
    }
}

impl ExportOnSave {
    /// Nothing was ever chosen: the design file has no word of it.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The formats a save writes, in their order.
    pub fn written(&self) -> Vec<&'static str> {
        EXPORT_ON_SAVE_FORMATS
            .into_iter()
            .filter(|format| self.formats.contains_key(*format))
            .collect()
    }
}

/// Why `path` cannot be a folder kept in the design: it must be relative,
/// go only downwards, and not into the folders where MitCad and git keep
/// their own data.
pub fn check_export_folder(path: &str) -> Result<(), String> {
    let plain = |name: &str| {
        !name.is_empty()
            && name != "."
            && name != ".."
            && !name.contains(':')
            && !name.chars().any(char::is_control)
            && !name.eq_ignore_ascii_case(".git")
            && !name.eq_ignore_ascii_case(".mitcad")
    };
    // On every system, as the design may be read on any.
    if path.split(['/', '\\']).all(plain) {
        Ok(())
    } else {
        Err(
            "the export folder kept in a design is a folder inside the design's own folder or its \
             project"
                .to_owned(),
        )
    }
}

/// The folder the files of the design at `design` go to; `project` is the
/// folder of its project. A folder kept in the design is made when it is
/// not there, as it is the design's own; it never leads outside, also not
/// through a link. `chosen` is the folder the user of this computer chose
/// for the design: it holds whatever the design says, and is not made (a
/// drive that is not connected is no reason to make a folder of its name).
/// Without `make` no folder is made: only where the files would go.
pub fn export_folder(
    folder: &ExportFolder,
    design: &Path,
    project: Option<&Path>,
    chosen: Option<&Path>,
    make: bool,
) -> Result<PathBuf, ExportFolderProblem> {
    if let Some(chosen) = chosen {
        return if chosen.is_dir() {
            Ok(chosen.to_owned())
        } else {
            Err(ExportFolderProblem::Missing)
        };
    }
    let own = design.parent().ok_or(ExportFolderProblem::Missing)?;
    let (base, path) = match folder {
        ExportFolder::Beside => {
            return if own.is_dir() {
                Ok(own.to_owned())
            } else {
                Err(ExportFolderProblem::Missing)
            };
        }
        ExportFolder::Computer => return Err(ExportFolderProblem::NotChosen),
        ExportFolder::Design { path } => (own, path),
        ExportFolder::Project { path } => {
            let project = project.ok_or(ExportFolderProblem::NoProject)?;
            if path.is_empty() {
                return if project.is_dir() {
                    Ok(project.to_owned())
                } else {
                    Err(ExportFolderProblem::Missing)
                };
            }
            (project, path)
        }
    };
    check_export_folder(path).map_err(|_| ExportFolderProblem::Outside)?;
    let relative: PathBuf = path.split(['/', '\\']).collect();
    // What the system reads out of the names must be names as well.
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(ExportFolderProblem::Outside);
    }
    let real_base = base
        .canonicalize()
        .map_err(|_| ExportFolderProblem::Missing)?;
    let target = base.join(&relative);
    // The part that is there already must be inside before anything is made
    // under it, and the whole of it afterwards.
    let there = target
        .ancestors()
        .find(|a| a.symlink_metadata().is_ok())
        .ok_or(ExportFolderProblem::Missing)?;
    let inside = |path: &Path| {
        path.canonicalize()
            .is_ok_and(|real| real.starts_with(&real_base))
    };
    if !inside(there) {
        return Err(ExportFolderProblem::Outside);
    }
    if !make {
        return Ok(target);
    }
    std::fs::create_dir_all(&target).map_err(|_| ExportFolderProblem::NotMade)?;
    if inside(&target) {
        Ok(target)
    } else {
        Err(ExportFolderProblem::Outside)
    }
}

/// The SHA-256 of a file as 64 hexadecimal digits, read in pieces: by it a
/// file written on save is known again.
pub fn file_sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Hasher::new();
    let mut piece = vec![0_u8; 1 << 16];
    loop {
        let read = file.read(&mut piece)?;
        if read == 0 {
            return Ok(hash.finish().to_string());
        }
        hash.update(&piece[..read]);
    }
}

impl<K: Kernel> Document<K> {
    /// What a save writes besides the design.
    pub fn export_on_save(&self) -> &ExportOnSave {
        &self.state.export_on_save
    }

    /// Sets what a save writes besides the design: an undo step `Export on
    /// Save` that recomputes nothing; none when nothing changes. Returns
    /// whether it changed.
    pub fn set_export_on_save(&mut self, setting: ExportOnSave) -> Result<bool, ModelError> {
        if let ExportFolder::Design { path } | ExportFolder::Project { path } = &setting.folder
            && !(path.is_empty() && matches!(setting.folder, ExportFolder::Project { .. }))
        {
            check_export_folder(path).map_err(invalid)?;
        }
        if self.state.export_on_save == setting {
            return Ok(false);
        }
        self.apply_with(|state| {
            state.export_on_save = setting;
            Ok(("Export on Save".to_owned(), (), false))
        })?;
        Ok(true)
    }

    /// Whether features after the timeline marker are left out of what the
    /// design shows, and so of what a save writes.
    pub fn is_rolled_back(&self) -> bool {
        self.state.marker < self.state.features.len()
    }

    /// What a file of the shown bodies is made of, as one short text: the
    /// bodies by what made them, where they are shown, their names and
    /// their looks, and `frame`'s place when they are written in a
    /// coordinate system. With `print` also what a slicer's file takes from
    /// the design: its print settings, materials and plates, the hidden
    /// bodies (a plate prints those it holds), and every feature (infill
    /// zones or a cosmetic thread can change the print and no body). The
    /// same text means the same file; it stays the same when only a comment
    /// or a parameter nothing uses changed, and from one session to the
    /// next.
    pub fn export_signature(&self, frame: Option<FeatureUid>, print: bool) -> String {
        let mut out = Fingerprint::new("export_on_save");
        let assembly = self.assembly();
        let shown = self.shown_instances();
        let all = if print { self.instances() } else { Vec::new() };
        let mut bodies = BTreeSet::new();
        for instances in [&shown, &all] {
            out.u64(instances.len() as u64);
            for instance in instances {
                out.str(&instance.body.to_string())
                    .str(&instance.path_name)
                    .str(&assembly.name(instance.component))
                    .str(&instance.name)
                    .bool(instance.visible);
                for row in &instance.transform.linear {
                    for value in row {
                        out.f64(*value);
                    }
                }
                for value in &instance.transform.translation {
                    out.f64(*value);
                }
                bodies.insert(instance.body);
            }
        }
        if print {
            // Also a body no occurrence places can be on a plate.
            bodies.extend(self.result.bodies.keys().copied());
        }
        for uid in &bodies {
            out.str(&uid.to_string());
            out.u128(self.result.bodies.get(uid).map_or(0, |body| body.version));
            for value in self.export_look_color(*uid) {
                out.f64(value);
            }
            let faces = self.face_colors(*uid);
            out.u64(faces.len() as u64);
            for face in faces {
                out.u64(face.face as u64);
                for value in face.color {
                    out.f64(value);
                }
            }
            out.str(&format!("{:?}", self.state.body_attributes.get(uid)));
        }
        if let Some(frame) = frame {
            out.str(&format!("{:?}", self.export_frame(frame).ok()));
        }
        if print {
            let state = &self.state;
            out.str(&format!(
                "{:?}{:?}{:?}{:?}",
                state.materials,
                state.appearances,
                state.component_materials,
                state.component_appearances
            ));
            out.str(&format!(
                "{:?}{:?}{:?}{:?}{:?}",
                state.print_profiles,
                state.purge_volumes,
                state.print_plates,
                state.filament_changes,
                state.nozzle_assignments
            ));
            // The print settings set on the design, its components and its
            // bodies are properties; other properties are in no file.
            for (owner, groups) in &state.properties.owners {
                for group in groups.iter() {
                    if print_set_of(&group.name).is_none() {
                        continue;
                    }
                    out.str(&format!("{owner:?}")).str(&group.name);
                    for property in &group.properties {
                        out.str(&property.key).str(&format!("{:?}", property.value));
                    }
                }
            }
            // A definition's parameters by their values: their ids are
            // numbered anew when a design is read.
            for entry in state.features.iter().take(state.marker) {
                let (def, params) = crate::def_json::marked(&entry.def);
                out.bool(entry.suppressed).str(&format!("{def:?}"));
                for id in params {
                    out.option(state.parameters.read_bits(id), |out, bits| {
                        out.u64(bits);
                    });
                }
            }
        }
        format!("{:032x}", out.finish())
    }

    /// A copy of the document for an export on another thread while this
    /// one is edited, drawn and computed: [`Document::fork`] whose bodies
    /// (those the design shows, or `all` of them) share nothing with this
    /// document's that anything writes into
    /// ([`Kernel::independent_copies`]). None when the kernel has no fork.
    /// Run on the document's own thread.
    pub fn fork_for_export(&self, all: bool) -> Result<Option<Document<K>>, KernelError> {
        let Some(mut fork) = self.fork() else {
            return Ok(None);
        };
        let shown: BTreeSet<BodyUid> = if all {
            self.result.bodies.keys().copied().collect()
        } else {
            self.shown_instances().iter().map(|i| i.body).collect()
        };
        let mut bodies = (*self.result.bodies).clone();
        let chosen: Vec<BodyUid> = bodies
            .keys()
            .copied()
            .filter(|uid| shown.contains(uid))
            .collect();
        let copies = {
            let shapes: Vec<&K::Shape> = chosen.iter().map(|uid| &bodies[uid].value).collect();
            self.kernel.independent_copies(&shapes)?
        };
        for (uid, copy) in chosen.iter().zip(copies) {
            if let Some(body) = bodies.get_mut(uid) {
                body.value = copy;
            }
        }
        fork.result.bodies = Arc::new(bodies);
        Ok(Some(fork))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        crate::testing::unique_temp_dir(name)
    }

    #[test]
    fn a_folder_kept_in_a_design_goes_only_downwards() {
        for good in ["exports", "to print/v2", "out\\step", ".hidden"] {
            assert_eq!(check_export_folder(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            "..",
            "../other",
            "a/../../b",
            "/etc",
            "\\\\server\\share",
            "C:\\Users",
            "c:out",
            "a//b",
            "./a",
            ".git/hooks",
            "x/.MITCAD",
            "a\nb",
        ] {
            assert!(check_export_folder(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_design_s_own_folder_is_made_and_a_computer_s_is_not() {
        let dir = folder("export-on-save-folder");
        let design = dir.join("Bracket.mitcad");
        let find = |f: &ExportFolder, chosen: Option<&Path>| {
            export_folder(f, &design, Some(&dir), chosen, true)
        };
        assert_eq!(find(&ExportFolder::Beside, None), Ok(dir.clone()));
        let own = ExportFolder::Design {
            path: "to print/v2".to_owned(),
        };
        let planned = export_folder(&own, &design, None, None, false).unwrap();
        assert!(!planned.exists());
        let made = find(&own, None).unwrap();
        assert_eq!(made, planned);
        assert_eq!(made, dir.join("to print").join("v2"));
        assert!(made.is_dir());
        assert_eq!(
            find(&ExportFolder::Computer, None),
            Err(ExportFolderProblem::NotChosen)
        );
        // The folder chosen on this computer holds whatever the design says.
        assert_eq!(find(&own, Some(&dir)), Ok(dir.clone()));
        let gone = dir.join("not connected");
        assert_eq!(
            find(&ExportFolder::Computer, Some(&gone)),
            Err(ExportFolderProblem::Missing)
        );
        assert!(!gone.exists());
        assert_eq!(
            export_folder(
                &ExportFolder::Project {
                    path: "out".to_owned()
                },
                &design,
                None,
                None,
                true
            ),
            Err(ExportFolderProblem::NoProject)
        );
    }

    #[test]
    fn a_design_from_elsewhere_writes_nothing_outside_its_folder() {
        let dir = folder("export-on-save-outside");
        let home = dir.join("design");
        std::fs::create_dir_all(&home).unwrap();
        let design = home.join("Bracket.mitcad");
        for path in ["../stolen", "a/../../stolen", "/stolen"] {
            let kept = ExportFolder::Design {
                path: path.to_owned(),
            };
            assert_eq!(
                export_folder(&kept, &design, None, None, true),
                Err(ExportFolderProblem::Outside),
                "{path}"
            );
        }
        // A link in the design's folder that leads out of it.
        #[cfg(unix)]
        {
            let elsewhere = dir.join("elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            std::os::unix::fs::symlink(&elsewhere, home.join("exports")).unwrap();
            for path in ["exports", "exports/deeper"] {
                let kept = ExportFolder::Design {
                    path: path.to_owned(),
                };
                assert_eq!(
                    export_folder(&kept, &design, None, None, true),
                    Err(ExportFolderProblem::Outside),
                    "{path}"
                );
            }
            assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
        }
        assert!(!dir.join("stolen").exists());
    }
}
