// SPDX-License-Identifier: MIT
//! The items of the CAM libraries where they live (mitcad#7226, docs/cam.md
//! "Where CNC items live"): copied from a place to another (the user's
//! library, the project's) or beside themselves, renamed and deleted with
//! one command for every kind, and who uses each.
//!
//! What goes into a project's library brings what it names: the holders of
//! the user's own that a machine's or a tool library's tools name and the
//! post of the user's own a machine writes with, so that a colleague who
//! opens the project has them too.

#[allow(unused_imports)]
use crate::ops::*;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use crate::cam::library::{self, CamLibrary, HolderFile};
use crate::cam::places::{self, CamItemKind};
use crate::cam::tool_library as tl;
use crate::cam::{CamMachine, CamTool, engine::my_post as my, templates};
use crate::kernel::Kernel;

/// An item of a library folder: its id (a fixture's is its name), its name
/// and its file.
struct Item {
    id: String,
    name: String,
    path: PathBuf,
}

/// The items of a kind in a library folder.
fn items(kind: CamItemKind, library: CamLibrary, folder: &Path) -> Vec<Item> {
    match kind {
        CamItemKind::Machine => library::read_library(library, folder)
            .0
            .into_iter()
            .map(|m| Item {
                name: if m.machine.name.trim().is_empty() {
                    m.id.clone()
                } else {
                    m.machine.name.clone()
                },
                id: m.id,
                path: m.path,
            })
            .collect(),
        CamItemKind::Post => library::read_posts(library, folder)
            .0
            .into_iter()
            .map(|p| Item {
                id: p.id,
                name: p.post.name,
                path: p.path,
            })
            .collect(),
        CamItemKind::ToolLibrary => tl::read_tool_libraries(library, folder)
            .0
            .into_iter()
            .map(|l| Item {
                id: l.id,
                name: l.name,
                path: l.path,
            })
            .collect(),
        CamItemKind::Holder => library::read_holders(library, folder)
            .0
            .into_iter()
            .map(|h| Item {
                id: h.id,
                name: h.holder.name,
                path: h.path,
            })
            .collect(),
        CamItemKind::Fixture => library::read_fixtures(folder)
            .into_iter()
            .map(|f| Item {
                id: f.name.clone(),
                name: f.name,
                path: f.path,
            })
            .collect(),
        CamItemKind::Template => templates::read_templates(folder)
            .0
            .into_iter()
            .map(|t| Item {
                id: t.id,
                name: t.template.name,
                path: t.path,
            })
            .collect(),
    }
}

/// The item `id` of a library, or in words that there is none.
fn item(
    kind: CamItemKind,
    library: CamLibrary,
    folder: &Path,
    id: &str,
) -> Result<Item, ModelError> {
    let key = HolderFile::key(id);
    items(kind, library, folder)
        .into_iter()
        .find(|i| i.id == id || (kind == CamItemKind::Fixture && HolderFile::key(&i.id) == key))
        .ok_or_else(|| no_such(library))
}

/// The refusal of an item that is not in the library.
fn no_such(library: CamLibrary) -> ModelError {
    invalid(match library {
        CamLibrary::User => "There is no such item in your library.",
        CamLibrary::Project => "There is no such item in the project's library.",
    })
}

/// The first of "name (2)", "name (3)"… that no item has.
fn free_name(name: &str, taken: &[Item]) -> String {
    let free = |candidate: &str| {
        let key = HolderFile::key(candidate);
        taken.iter().all(|i| HolderFile::key(&i.name) != key)
    };
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|candidate| free(candidate))
        .unwrap_or_else(|| name.to_owned())
}

/// `id`, or the first of "id-2", "id-3"… that no item has.
fn free_id(id: &str, taken: &[Item]) -> String {
    let base: String = id.chars().take(56).collect();
    std::iter::once(id.to_owned())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|candidate| taken.iter().all(|i| !i.id.eq_ignore_ascii_case(candidate)))
        .unwrap_or(base)
}

/// Writes the item in the file `from` into `folder` as `id`, named `name`;
/// the file written.
fn write_as(
    kind: CamItemKind,
    from: &Path,
    folder: &Path,
    id: &str,
    name: &str,
) -> Result<PathBuf, ModelError> {
    let read = || {
        std::fs::read_to_string(from)
            .map_err(|e| invalid(format!("The library's file cannot be read: {e}")))
    };
    match kind {
        CamItemKind::Machine => {
            let (_, mut machine) = library::parse_machine(id, &read()?).map_err(invalid)?;
            name.clone_into(&mut machine.machine.name);
            library::write_machine(folder, id, &machine)
                .map(|(path, _)| path)
                .map_err(invalid)
        }
        CamItemKind::Post => {
            let mut post = crate::cam::engine::MyPost::parse_text(&read()?).map_err(invalid)?;
            name.clone_into(&mut post.name);
            library::write_post(folder, id, &post).map_err(invalid)
        }
        CamItemKind::ToolLibrary => {
            let (_, _, tools) = tl::parse_tool_library(&read()?).map_err(invalid)?;
            tl::write_tool_library(folder, id, name, &tools, None)
                .map(|(path, _)| path)
                .map_err(invalid)
        }
        CamItemKind::Holder => {
            let value: Value = serde_json::from_str(&read()?)
                .map_err(|e| invalid(format!("The holder cannot be read: {e}")))?;
            let mut holder = HolderFile::parse(&value).map_err(invalid)?;
            name.clone_into(&mut holder.name);
            library::write_holder(folder, id, &holder).map_err(invalid)
        }
        CamItemKind::Template => {
            let mut template = templates::parse_template(&read()?).map_err(invalid)?;
            name.clone_into(&mut template.name);
            templates::write_template(folder, id, &mut template, None)
                .map(|(path, _)| path)
                .map_err(invalid)
        }
        CamItemKind::Fixture => {
            let fixture = library::FixtureFile {
                name: name.to_owned(),
                path: from.to_path_buf(),
            };
            // A design file saved in a project keeps its shapes in the
            // project's store: the copy holds them itself.
            let text = library::fixture_text(&fixture).map_err(invalid)?;
            let (state, warnings) = crate::file::load_state_at(&text, from)
                .map_err(|e| invalid(format!("The fixture {name} cannot be read: {e}")))?;
            if !warnings.is_empty() {
                return Err(invalid(format!(
                    "The fixture {name} cannot be copied whole: open its design to see why."
                )));
            }
            let path = library::fixture_path(folder, name);
            library::write_fixture(&path, &crate::file::single_file(&state)).map_err(invalid)?;
            Ok(path)
        }
    }
}

/// A name as an item of the kind can have it.
fn checked_name(kind: CamItemKind, name: &str) -> Result<String, ModelError> {
    if kind == CamItemKind::Fixture {
        return library::fixture_name(name).map_err(invalid);
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(invalid("Give the item a name."));
    }
    Ok(name)
}

/// Where a library item goes: [`CamLibraryItemsCommands::copy_cam_library_item`].
#[derive(Debug, Clone, Copy)]
pub struct CopyTo<'a> {
    pub library: CamLibrary,
    /// The copy's name; the item's own when left out ("Name (2)" beside
    /// itself).
    pub name: Option<&'a str>,
    /// Replaces the item of that name there.
    pub replace: bool,
    /// The revision read of the one replaced.
    pub expected: Option<&'a str>,
}

/// Whether the copy may take the place of `same`, or in words why not.
fn may_replace(same: &Item, to: &CopyTo<'_>) -> Result<(), ModelError> {
    if !to.replace {
        let name = &same.name;
        return Err(invalid(match to.library {
            CamLibrary::User => format!(
                "Your library has an item named {name}: replace it, or give this one another name."
            ),
            CamLibrary::Project => format!(
                "The project's library has an item named {name}: replace it, or give this one another name."
            ),
        }));
    }
    places::check_revision(&same.name, to.expected, &same.path).map_err(invalid)
}

/// Commands and queries of this file, on a document.
pub trait CamLibraryItemsCommands<K: Kernel> {
    /// The project whose CAM library the design reads: `given`, else the
    /// project the design's file is in.
    fn cam_project(&self, given: Option<&Path>) -> Option<PathBuf>;

    /// Copies an item of a library into the other place, or beside itself
    /// (`cam_item_copy`): refused when the place has one of its name,
    /// unless it is replaced. The design does not change. `{id, name,
    /// path, revision, replaced, brought}`, `brought` what came along
    /// ([`Self::bring_cam_items`]).
    fn copy_cam_library_item(
        &self,
        kind: CamItemKind,
        from: CamLibrary,
        id: &str,
        to: CopyTo<'_>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Copies a holder of the user's own the design keeps into a library
    /// (`cam_item_copy` with `library` `design`), as
    /// [`Self::copy_cam_library_item`]. The design keeps its own.
    fn copy_cam_design_holder(
        &self,
        id: &str,
        to: CopyTo<'_>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Refuses a change of a library's machine whose file is no longer the
    /// version `expected`, when one is named (`expected_version`).
    fn check_cam_library_version(
        &self,
        library: CamLibrary,
        project: Option<&Path>,
        id: &str,
        expected: Option<u32>,
    ) -> Result<(), ModelError>;

    /// Copies one of MitCad's example machines into a library
    /// (`cam_item_copy` with `library` `examples`), as
    /// [`Self::copy_cam_library_item`].
    fn copy_cam_example_machine_to(
        &self,
        id: &str,
        to: CopyTo<'_>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Names a holder, a fixture or a template of a library anew
    /// (`cam_item_rename`), refused when the library has one of that name,
    /// when the file changed since `expected` was read, and for a holder
    /// that tools of the libraries' machines name. `{id, name, path,
    /// revision}`.
    fn rename_cam_library_item(
        &self,
        kind: CamItemKind,
        library: CamLibrary,
        id: &str,
        name: &str,
        project: Option<&Path>,
        expected: Option<&str>,
    ) -> Result<Value, ModelError>;

    /// Takes an item's file out of a library (`cam_item_delete`), refused
    /// when it changed since `expected` was read. Designs keep the copies
    /// they have.
    fn delete_cam_library_item(
        &self,
        kind: CamItemKind,
        library: CamLibrary,
        id: &str,
        project: Option<&Path>,
        expected: Option<&str>,
    ) -> Result<(), ModelError>;

    /// The `cam_item_uses` query: who uses an item of a library, `{design:
    /// [...], libraries: [...]}` in words: the design's setups on a copy of
    /// a machine, the tools that name a holder, the machines that write
    /// with a post, the tools taken from a tool library.
    fn cam_item_uses_json(
        &self,
        kind: CamItemKind,
        library: CamLibrary,
        id: &str,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// After the machine or the tool library `id` was written into the
    /// project's library: the holders of the user's own its tools name and
    /// the post of the user's own a machine writes with, copied into the
    /// project where it has none of the name (the design's copy, else the
    /// user's library's). `[{kind, name}]`.
    fn bring_cam_items(
        &self,
        kind: CamItemKind,
        id: &str,
        project: Option<&Path>,
    ) -> Result<Vec<Value>, ModelError>;
}

/// A tool of a machine in words, as a message or a list names it.
fn tool_on(tool: &CamTool, machine: &str) -> String {
    format!("T{} {} on {machine}", tool.number, tool.name)
}

fn machine_name(id: &str, machine: &crate::cam::engine::Machine) -> String {
    if machine.name.trim().is_empty() {
        id.to_owned()
    } else {
        machine.name.clone()
    }
}

/// Whether a tool names the holder of the key ([`HolderFile::key`]).
fn names_holder(tool: &CamTool, key: &str) -> bool {
    tool.holder
        .as_deref()
        .is_some_and(|h| HolderFile::key(h) == key)
}

impl<K: Kernel> CamLibraryItemsCommands<K> for Document<K> {
    fn cam_project(&self, given: Option<&Path>) -> Option<PathBuf> {
        given.map(Path::to_path_buf).or_else(|| {
            let folder = self.source_directory()?;
            // (`find` starts from the folder of the file it is given.)
            mitcad_model::Project::find(&folder.join("design"))
                .map(|project| project.root().to_path_buf())
        })
    }

    fn copy_cam_library_item(
        &self,
        kind: CamItemKind,
        from: CamLibrary,
        id: &str,
        to: CopyTo<'_>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let project = project.as_deref();
        let source_folder = library::library_folder(from, project).map_err(invalid)?;
        let source = item(kind, from, &source_folder, id)?;
        let folder = library::library_folder(to.library, project).map_err(invalid)?;
        let there = items(kind, to.library, &folder);
        let beside = from == to.library;
        let name = match to.name {
            Some(name) => checked_name(kind, name)?,
            None if beside => checked_name(kind, &free_name(&source.name, &there))?,
            None => source.name.clone(),
        };
        let key = HolderFile::key(&name);
        // An item is known by its name; machines, posts and tool libraries
        // are named by their ids too, which their copies keep.
        let by_id = !beside
            && to.name.is_none()
            && matches!(
                kind,
                CamItemKind::Machine | CamItemKind::Post | CamItemKind::ToolLibrary
            );
        let same = there
            .iter()
            .find(|i| by_id && i.id == source.id)
            .or_else(|| there.iter().find(|i| HolderFile::key(&i.name) == key));
        if let Some(same) = same {
            if beside && same.path == source.path {
                return Err(invalid("Give the copy another name."));
            }
            may_replace(same, &to)?;
        }
        let new_id = match same {
            Some(same) => same.id.clone(),
            None if kind == CamItemKind::Template && there.iter().any(|i| i.id == source.id) => {
                templates::new_template_id()
            }
            None => free_id(&source.id, &there),
        };
        // A fixture replaced keeps its file's name as it is written.
        let kept_name = match (kind, same) {
            (CamItemKind::Fixture, Some(same)) => same.name.clone(),
            _ => name,
        };
        let path = write_as(kind, &source.path, &folder, &new_id, &kept_name)?;
        let brought = if to.library == CamLibrary::Project {
            self.bring_cam_items(kind, &new_id, project)?
        } else {
            Vec::new()
        };
        Ok(json!({
            "id": if kind == CamItemKind::Fixture { &kept_name } else { &new_id },
            "name": kept_name,
            "path": path.display().to_string(),
            "revision": places::revision(&path),
            "replaced": same.is_some(),
            "brought": brought,
        }))
    }

    fn copy_cam_design_holder(
        &self,
        id: &str,
        to: CopyTo<'_>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let kind = CamItemKind::Holder;
        let mut holder = self
            .state()
            .cam
            .holders
            .iter()
            .find(|h| h.id == id)
            .ok_or_else(|| invalid("The design keeps no such holder."))?
            .read()
            .map_err(invalid)?;
        if let Some(name) = to.name {
            holder.name = checked_name(kind, name)?;
        }
        let project = self.cam_project(project);
        let folder = library::library_folder(to.library, project.as_deref()).map_err(invalid)?;
        let there = items(kind, to.library, &folder);
        let key = HolderFile::key(&holder.name);
        let same = there.iter().find(|i| HolderFile::key(&i.name) == key);
        if let Some(same) = same {
            may_replace(same, &to)?;
        }
        let new_id = same.map_or_else(|| free_id(id, &there), |same| same.id.clone());
        let path = library::write_holder(&folder, &new_id, &holder).map_err(invalid)?;
        Ok(json!({
            "id": new_id,
            "name": holder.name,
            "path": path.display().to_string(),
            "revision": places::revision(&path),
            "replaced": same.is_some(),
            "brought": [],
        }))
    }

    fn check_cam_library_version(
        &self,
        library: CamLibrary,
        project: Option<&Path>,
        id: &str,
        expected: Option<u32>,
    ) -> Result<(), ModelError> {
        if expected.is_none() {
            return Ok(());
        }
        let project = self.cam_project(project);
        let folder = library::library_folder(library, project.as_deref()).map_err(invalid)?;
        library::check_machine_version(&folder, id, expected).map_err(invalid)
    }

    fn copy_cam_example_machine_to(
        &self,
        id: &str,
        to: CopyTo<'_>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let kind = CamItemKind::Machine;
        let (_, mut machine) = library::example_machines()
            .into_iter()
            .find(|(_, m)| m.id == id)
            .ok_or_else(|| invalid("MitCad has no example machine of that id."))?;
        if let Some(name) = to.name {
            machine.machine.name = checked_name(kind, name)?;
        }
        let project = self.cam_project(project);
        let folder = library::library_folder(to.library, project.as_deref()).map_err(invalid)?;
        let there = items(kind, to.library, &folder);
        let key = HolderFile::key(&machine.machine.name);
        let same = there
            .iter()
            .find(|i| to.name.is_none() && i.id == id)
            .or_else(|| there.iter().find(|i| HolderFile::key(&i.name) == key));
        if let Some(same) = same {
            may_replace(same, &to)?;
        }
        let new_id = same.map_or_else(|| free_id(id, &there), |same| same.id.clone());
        let (path, _) = library::write_machine(&folder, &new_id, &machine).map_err(invalid)?;
        Ok(json!({
            "id": new_id,
            "name": machine.machine.name,
            "path": path.display().to_string(),
            "revision": places::revision(&path),
            "replaced": same.is_some(),
            "brought": [],
        }))
    }

    fn rename_cam_library_item(
        &self,
        kind: CamItemKind,
        library: CamLibrary,
        id: &str,
        name: &str,
        project: Option<&Path>,
        expected: Option<&str>,
    ) -> Result<Value, ModelError> {
        if !matches!(
            kind,
            CamItemKind::Holder | CamItemKind::Fixture | CamItemKind::Template
        ) {
            return Err(invalid(
                "Only holders, fixtures and templates are renamed so: edit the machine, the post or the tool library.",
            ));
        }
        let project = self.cam_project(project);
        let project = project.as_deref();
        let folder = library::library_folder(library, project).map_err(invalid)?;
        let found = item(kind, library, &folder, id)?;
        let name = checked_name(kind, name)?;
        places::check_revision(&found.name, expected, &found.path).map_err(invalid)?;
        let key = HolderFile::key(&name);
        if items(kind, library, &folder)
            .iter()
            .any(|i| i.path != found.path && HolderFile::key(&i.name) == key)
        {
            return Err(invalid(match library {
                CamLibrary::User => format!("Your library has an item named {name} already."),
                CamLibrary::Project => {
                    format!("The project's library has an item named {name} already.")
                }
            }));
        }
        if kind == CamItemKind::Holder && HolderFile::key(&found.name) != key {
            let uses = self.cam_item_uses_json(kind, library, id, project)?;
            let count = uses["libraries"].as_array().map_or(0, Vec::len);
            if count > 0 {
                return Err(invalid(
                    "Tools of the libraries' machines name this holder: duplicate it, or give those tools another holder first.",
                ));
            }
        }
        let path = if kind == CamItemKind::Fixture {
            let path = library::fixture_path(&folder, &name);
            std::fs::rename(&found.path, &path)
                .map_err(|e| invalid(format!("The fixture's file cannot be renamed: {e}")))?;
            path
        } else {
            write_as(kind, &found.path, &folder, &found.id, &name)?
        };
        Ok(json!({
            "id": if kind == CamItemKind::Fixture { &name } else { &found.id },
            "name": name,
            "path": path.display().to_string(),
            "revision": places::revision(&path),
        }))
    }

    fn delete_cam_library_item(
        &self,
        kind: CamItemKind,
        library: CamLibrary,
        id: &str,
        project: Option<&Path>,
        expected: Option<&str>,
    ) -> Result<(), ModelError> {
        let project = self.cam_project(project);
        let folder = library::library_folder(library, project.as_deref()).map_err(invalid)?;
        // By its file: one that cannot be read is deleted too.
        let path = kind.file(&folder, id).ok_or_else(|| no_such(library))?;
        places::check_revision("The item", expected, &path).map_err(invalid)?;
        std::fs::remove_file(&path)
            .map_err(|e| invalid(format!("The library's file cannot be deleted: {e}")))
    }

    fn cam_item_uses_json(
        &self,
        kind: CamItemKind,
        library: CamLibrary,
        id: &str,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let project = project.as_deref();
        let folder = library::library_folder(library, project).map_err(invalid)?;
        let found = item(kind, library, &folder, id)?;
        let key = HolderFile::key(&found.name);
        let controller = format!("{}{}", my::PREFIX, found.id);
        let cam = &self.state().cam;
        let mut design: Vec<String> = Vec::new();
        let mut libraries: Vec<String> = Vec::new();
        let uses_tool = |tool: &CamTool| match kind {
            CamItemKind::Holder => names_holder(tool, &key),
            CamItemKind::ToolLibrary => tool
                .source
                .as_ref()
                .is_some_and(|s| s.library == library.id() && s.file == found.id),
            _ => false,
        };
        for m in &cam.machines {
            let name = machine_name(&m.id, &m.machine);
            design.extend(
                m.tools
                    .tools
                    .iter()
                    .filter(|t| uses_tool(t))
                    .map(|t| tool_on(t, &name)),
            );
            if kind == CamItemKind::Post && m.machine.controller == controller {
                design.push(name);
            } else if kind == CamItemKind::Machine
                && m.origin
                    .as_ref()
                    .is_some_and(|o| o.library == library.id() && o.id == found.id)
            {
                design.extend(
                    cam.setups
                        .iter()
                        .filter(|s| s.machine.as_deref() == Some(m.id.as_str()))
                        .map(|s| s.name.clone()),
                );
            }
        }
        for (place, folder) in places::reading_places(project) {
            for m in library::read_library(place, &folder).0 {
                let name = machine_name(&m.id, &m.machine);
                libraries.extend(
                    m.tools
                        .tools
                        .iter()
                        .filter(|t| uses_tool(t))
                        .map(|t| tool_on(t, &name)),
                );
                if kind == CamItemKind::Post && m.machine.controller == controller {
                    libraries.push(name);
                }
            }
        }
        Ok(json!({"design": design, "libraries": libraries}))
    }

    fn bring_cam_items(
        &self,
        kind: CamItemKind,
        id: &str,
        project: Option<&Path>,
    ) -> Result<Vec<Value>, ModelError> {
        let project = self.cam_project(project);
        let Some(project) = project.as_deref() else {
            return Ok(Vec::new());
        };
        let folder =
            library::library_folder(CamLibrary::Project, Some(project)).map_err(invalid)?;
        let (tools, controller): (Vec<CamTool>, Option<String>) = match kind {
            CamItemKind::Machine => library::read_library(CamLibrary::Project, &folder)
                .0
                .into_iter()
                .find(|m| m.id == id)
                .map(|m| (m.tools.tools, Some(m.machine.controller)))
                .unwrap_or_default(),
            CamItemKind::ToolLibrary => tl::read_tool_libraries(CamLibrary::Project, &folder)
                .0
                .into_iter()
                .find(|l| l.id == id)
                .map(|l| (l.tools.into_iter().map(|t| t.tool).collect(), None))
                .unwrap_or_default(),
            CamItemKind::Template => {
                let machine: Option<CamMachine> = templates::find_template(&folder, id)
                    .ok()
                    .and_then(|t| t.template.machine);
                (Vec::new(), machine.map(|m| m.machine.controller))
            }
            _ => return Ok(Vec::new()),
        };
        let mut brought = Vec::new();
        let mut keys: Vec<String> = library::read_holders(CamLibrary::Project, &folder)
            .0
            .iter()
            .map(|h| HolderFile::key(&h.holder.name))
            .collect();
        for name in tools.iter().filter_map(|t| t.holder.as_deref()) {
            let key = HolderFile::key(name);
            if key.is_empty() || keys.contains(&key) {
                continue;
            }
            let Some(holder) = self.cam_own_holder(name, Some(project)) else {
                continue; // a holder of the holder library
            };
            let there = items(CamItemKind::Holder, CamLibrary::Project, &folder);
            let new_id = free_id(&super::part_holders::id_of(&holder.name), &there);
            library::write_holder(&folder, &new_id, &holder).map_err(invalid)?;
            brought.push(json!({"kind": "holder", "name": holder.name}));
            keys.push(key);
        }
        if let Some(post_id) = controller.as_deref().and_then(my::post_id)
            && CamItemKind::Post.file(&folder, post_id).is_none()
        {
            let post = self
                .state()
                .cam
                .post(post_id)
                .and_then(|p| p.read().ok())
                .or_else(|| {
                    let folder = library::library_folder(CamLibrary::User, None).ok()?;
                    library::read_posts(CamLibrary::User, &folder)
                        .0
                        .into_iter()
                        .find(|p| p.id == post_id)
                        .map(|p| p.post)
                });
            if let Some(post) = post {
                library::write_post(&folder, post_id, &post).map_err(invalid)?;
                brought.push(json!({"kind": "post", "name": post.name}));
            }
        }
        Ok(brought)
    }
}
