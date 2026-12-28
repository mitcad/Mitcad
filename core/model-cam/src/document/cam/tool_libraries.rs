// SPDX-License-Identifier: MIT
//! Standard tool libraries, tool cribs and the design's copies
//! ([`crate::cam::tool_library`]; docs/cam.md, "Standard tool libraries
//! and tool cribs"):
//!
//! - **Standard libraries** listed (`cam_tool_libraries`), made, renamed
//!   or taken out (`cam_tool_library_put`, `cam_tool_library_delete`), and
//!   their tools put or taken out (`cam_tool_library_tool_put`,
//!   `cam_tool_library_tool_delete`). Only the files change. A copy of a
//!   default library gets the tools MitCad has added since
//!   (`cam_default_tools`, `cam_default_tools_add`).
//! - **Tool cribs** (a library machine's tools): a library tool added as a
//!   numbered entry (`cam_crib_add`), how each entry stands to its library
//!   tool with the fields that differ (`cam_crib_changes`), entries updated
//!   from the library (`cam_crib_update`), and a field given back to the
//!   library (`cam_crib_back_to_library`).
//! - **A library from the cribs**: the cribs' tools that are not from a
//!   library, grouped by the same tool (`cam_crib_groups`), and a standard
//!   library made or added to from the groups chosen, each entry linked to
//!   its library tool without a value changed (`cam_tool_library_from_cribs`).
//! - **The design's copy** of a machine against its crib
//!   (`cam_design_tool_changes`) and tools updated from it
//!   (`cam_design_tool_update`, one undo step; the operations that cut with
//!   them regenerate).
//!
//! Every file save may name the version it read (`expected_version`): one
//! made elsewhere in between refuses it, for a library folder the shop
//! shares.

#[allow(unused_imports)]
use crate::ops::*;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use crate::cam::library::{self, CamLibrary, LibraryMachine};
use crate::cam::places;
use crate::cam::tool_files;
use crate::cam::tool_library::{
    self as tl, CribStatus, CribToolRef, LibraryTool, LibraryToolRef, ToolLibrary, as_library_tool,
    crib_entry, crib_status,
};
use crate::cam::{CamMachine, CamTool, CamToolInput, MAX_TOOLS, OperationKind};
use crate::kernel::Kernel;

fn folder(kind: CamLibrary, project: Option<&Path>) -> Result<PathBuf, ModelError> {
    library::library_folder(kind, project).map_err(invalid)
}

fn library_kind(text: &str) -> Result<CamLibrary, ModelError> {
    CamLibrary::parse(text)
        .ok_or_else(|| invalid(format!("“{text}” is no library: user or project")))
}

/// A standard library by its id.
fn tool_library(
    kind: CamLibrary,
    id: &str,
    project: Option<&Path>,
) -> Result<(PathBuf, ToolLibrary), ModelError> {
    let folder = folder(kind, project)?;
    let (found, _) = tl::read_tool_libraries(kind, &folder);
    let item = found
        .into_iter()
        .find(|l| l.id == id)
        .ok_or_else(|| invalid("There is no such tool library."))?;
    Ok((folder, item))
}

/// A library machine (a crib) by its id.
fn crib(
    kind: CamLibrary,
    id: &str,
    project: Option<&Path>,
) -> Result<(PathBuf, LibraryMachine), ModelError> {
    let folder = folder(kind, project)?;
    let (found, _) = library::read_library(kind, &folder);
    let item = found
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| invalid("The library has no such machine."))?;
    Ok((folder, item))
}

fn as_machine(item: &LibraryMachine) -> CamMachine {
    CamMachine {
        id: item.id.clone(),
        machine: item.machine.clone(),
        tools: item.tools.clone(),
        origin: None,
    }
}

/// The library tool a crib entry's source names, if it is still there
/// (libraries read once per call: `cache`).
fn source_tool<'a>(
    tool: &CamTool,
    project: Option<&Path>,
    cache: &'a mut Vec<(CamLibrary, Vec<ToolLibrary>)>,
) -> Option<&'a LibraryTool> {
    let source = tool.source.as_ref()?;
    let kind = CamLibrary::parse(&source.library)?;
    if !cache.iter().any(|(k, _)| *k == kind) {
        let found = library::library_folder(kind, project)
            .map(|f| tl::read_tool_libraries(kind, &f).0)
            .unwrap_or_default();
        cache.push((kind, found));
    }
    let (_, libraries) = cache.iter().find(|(k, _)| *k == kind)?;
    libraries
        .iter()
        .find(|l| l.id == source.file)
        .and_then(|l| l.get(&source.tool))
}

/// The cribs' tools that could join a standard library: not from one
/// already, grouped by the same tool
/// ([`tl::same_tool_key`]) of the same name (case and spaces aside), never
/// two of one machine (an up-cut and a down-cut bit look the same to the
/// model: a machine holding both holds two tools), in the order they are
/// first met (machines by id, tools by number): (machine index, tool) per
/// member.
fn crib_groups(machines: &[LibraryMachine]) -> Vec<Vec<(usize, &CamTool)>> {
    let mut keys: Vec<String> = Vec::new();
    let mut groups: Vec<Vec<(usize, &CamTool)>> = Vec::new();
    for (m, machine) in machines.iter().enumerate() {
        for tool in &machine.tools.tools {
            if tool.source.is_some() {
                continue;
            }
            let name: String = tool
                .name
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let key = format!("{name}\n{}", tl::same_tool_key(tool));
            let found = (0..groups.len())
                .find(|&i| keys[i] == key && groups[i].iter().all(|(other, _)| *other != m));
            match found {
                Some(i) => groups[i].push((m, tool)),
                None => {
                    keys.push(key);
                    groups.push(vec![(m, tool)]);
                }
            }
        }
    }
    groups
}

fn library_json(l: &ToolLibrary) -> Value {
    json!({
        "library": l.library.id(),
        "id": l.id,
        "name": l.name,
        "version": l.version,
        "path": l.path.display().to_string(),
        "revision": places::revision(&l.path),
        "tools": l.tools,
    })
}

/// Commands and queries of this file, on a document.
pub trait CamToolLibrariesCommands<K: Kernel> {
    /// The `cam_tool_libraries` query: the standard libraries of the
    /// user's folder and the project's, `{libraries: [{library, id, name,
    /// version, path, tools: [{id, version, tool}]}], problems}`.
    fn cam_tool_libraries_json(&self, project: Option<&Path>) -> Value;

    /// Makes a standard library (`new`, empty; refused when the id is
    /// taken) or renames one (`cam_tool_library_put`). Returns the file and
    /// its version.
    fn put_cam_tool_library(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        id: &str,
        name: &str,
        new: bool,
        expected: Option<u32>,
    ) -> Result<(PathBuf, u32), ModelError>;

    /// Takes a standard library's file out (`cam_tool_library_delete`); the
    /// cribs that took tools from it keep them (`library_tool_gone`).
    fn delete_cam_tool_library(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        id: &str,
    ) -> Result<(), ModelError>;

    /// Puts a tool into a standard library (`cam_tool_library_tool_put`):
    /// the tool of `tool_id` replaced (its version counted up when it
    /// changed), or a new tool with a new id. Lengths with units as
    /// `cam_tool_put` takes them; the number is not kept. Returns the tool
    /// as kept and the file's new version.
    fn put_cam_tool_library_tool(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        tool_id: Option<&str>,
        tool: &CamToolInput,
        expected: Option<u32>,
    ) -> Result<(LibraryTool, u32), ModelError>;

    /// The `cam_default_tools` query: what MitCad's default library `file`
    /// has that the copy in the library folder has not
    /// ([`tl::default_tools_for`]): `{tools: [{id, version, tool, changes,
    /// edited}]}`, `changes` the fields that differ, null for a tool the
    /// copy has not, `edited` whether the user changed the copy's.
    fn cam_default_tools_json(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
    ) -> Result<Value, ModelError>;

    /// Puts tools of MitCad's default library into its copy
    /// (`cam_default_tools_add`): those of `ids` among
    /// [`tl::default_tools_for`], when left out every one but those the user
    /// changed in the copy; the copy's other tools stay as they are. Returns the ids added, those changed and the
    /// file's version (as it was when nothing was put).
    fn add_cam_default_tools(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        ids: Option<&[String]>,
        expected: Option<u32>,
    ) -> Result<(Vec<String>, Vec<String>, u32), ModelError>;

    /// Takes a tool out of a standard library
    /// (`cam_tool_library_tool_delete`); the file's new version.
    fn delete_cam_tool_library_tool(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        tool_id: &str,
        expected: Option<u32>,
    ) -> Result<u32, ModelError>;

    /// Adds a library tool to a crib (`cam_crib_add`): a numbered entry
    /// naming its library tool, at `number` when it is free, else the
    /// next free one ([`tool_files::place_tools`]). Returns the number and
    /// the machine file's new version.
    fn add_cam_crib_tool(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        from: &LibraryToolRef,
        number: Option<u32>,
        expected: Option<u32>,
    ) -> Result<(u32, u32), ModelError>;

    /// The `cam_crib_groups` query: the tools of a library's cribs that are
    /// not from a standard library, grouped by the
    /// same tool of the same name, never two of one machine, `{groups: [{tool, members: [{machine, machine_name,
    /// number, name, own: [field]}]}]}`: `tool` the library tool the group
    /// would make, `own` the fields a member would keep as its own.
    fn cam_crib_groups_json(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Builds a standard library from crib tools
    /// (`cam_tool_library_from_cribs`): one library tool per group of
    /// `groups` (the same tool in the cribs of library `kind`, none from a
    /// library yet), into the library file `file` (made, named `name`, when
    /// `new`), and every member linked to it: its values unchanged, the
    /// fields where it differs kept as its own, so nothing cuts or posts
    /// differently. Returns `{file, version, tools: [id], linked,
    /// machines: [{machine, version}]}`.
    #[allow(clippy::too_many_arguments)]
    fn build_cam_tool_library_from_cribs(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        name: Option<&str>,
        new: bool,
        groups: &[Vec<CribToolRef>],
        expected: Option<u32>,
    ) -> Result<Value, ModelError>;

    /// The `cam_crib_changes` query: how each tool of a crib stands to its
    /// library tool, `{machine, version, tools: [{number, name, status,
    /// source, library_version, changes: [{field, now, then, own}]}]}`
    /// (`status`: `crib_only`, `up_to_date`, `library_changed`,
    /// `library_tool_gone`).
    fn cam_crib_changes_json(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
    ) -> Result<Value, ModelError>;

    /// Updates crib entries from their library tools (`cam_crib_update`):
    /// those of `numbers`, or every one whose library changed; an entry
    /// keeps its number and own values. Returns the numbers updated and
    /// the file's new version (none written when nothing changed).
    fn update_cam_crib(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        numbers: Option<&[u32]>,
        expected: Option<u32>,
    ) -> Result<(Vec<u32>, u32), ModelError>;

    /// Gives a crib entry's own field back to its library tool
    /// (`cam_crib_back_to_library`): the library's value, kept as its own
    /// no longer; without a field every field where the entry differs from
    /// it (mitcad#7226: Reset All). The file's new version.
    fn cam_crib_back_to_library(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        number: u32,
        field: Option<&str>,
        expected: Option<u32>,
    ) -> Result<u32, ModelError>;

    /// The `cam_design_tool_changes` query: each tool of the design's
    /// machine against its crib (the library machine it was copied from),
    /// `{machine, crib: {library, id, version} | null, tools: [{number,
    /// name, status, changes, used_by}]}` (`status`: `same`,
    /// `crib_changed`, `not_in_crib`; `used_by`: the operations that cut
    /// with it).
    fn cam_design_tool_changes_json(
        &self,
        machine: &str,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Updates the design's tools of `numbers` from the machine's crib
    /// (`cam_design_tool_update`, one undo step, `Update CAM Tools`); the
    /// operations that cut with them regenerate. With `field` that field
    /// of the tools alone (mitcad#7226: back to the library's value).
    /// Returns the numbers updated.
    fn update_cam_design_tools(
        &mut self,
        machine: &str,
        numbers: &[u32],
        field: Option<&str>,
        project: Option<&Path>,
    ) -> Result<Vec<u32>, ModelError>;
}

impl<K: Kernel> CamToolLibrariesCommands<K> for Document<K> {
    fn cam_tool_libraries_json(&self, project: Option<&Path>) -> Value {
        let mut libraries = Vec::new();
        let mut problems = Vec::new();
        for kind in CamLibrary::ALL {
            let Ok(folder) = library::library_folder(kind, project) else {
                continue;
            };
            let (found, trouble) = tl::read_tool_libraries(kind, &folder);
            libraries.extend(found.iter().map(library_json));
            problems.extend(trouble);
        }
        json!({"libraries": libraries, "problems": problems})
    }

    fn put_cam_tool_library(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        id: &str,
        name: &str,
        new: bool,
        expected: Option<u32>,
    ) -> Result<(PathBuf, u32), ModelError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("A tool library needs a name."));
        }
        if new {
            let folder = folder(kind, project)?;
            return tl::write_tool_library(&folder, id, name, &[], Some(0)).map_err(invalid);
        }
        let (folder, item) = tool_library(kind, id, project)?;
        tl::write_tool_library(
            &folder,
            id,
            name,
            &item.tools,
            Some(expected.unwrap_or(item.version)),
        )
        .map_err(invalid)
    }

    fn delete_cam_tool_library(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        id: &str,
    ) -> Result<(), ModelError> {
        let folder = folder(kind, project)?;
        tl::remove_tool_library(&folder, id).map_err(invalid)
    }

    fn put_cam_tool_library_tool(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        tool_id: Option<&str>,
        tool: &CamToolInput,
        expected: Option<u32>,
    ) -> Result<(LibraryTool, u32), ModelError> {
        let (folder, mut item) = tool_library(kind, file, project)?;
        let mut numbered = tool.clone();
        numbered.number = numbered.number.max(1);
        let resolved = numbered.resolve(self.parameters()).map_err(invalid)?;
        let mut kept = as_library_tool(&resolved);
        let stored = match tool_id {
            Some(id) => {
                let slot = item
                    .tools
                    .iter_mut()
                    .find(|t| t.id == id)
                    .ok_or_else(|| invalid("The tool library has no such tool."))?;
                // An editor that does not send the speeds per material
                // leaves them as they were.
                if tool.cutting_data.is_none() {
                    kept.cutting_data = slot.tool.cutting_data.clone();
                }
                if slot.tool != kept {
                    slot.tool = kept;
                    slot.version += 1;
                }
                slot.clone()
            }
            None => {
                if item.tools.len() >= tl::MAX_LIBRARY_TOOLS {
                    return Err(invalid(format!(
                        "A standard library holds at most {} tools.",
                        tl::MAX_LIBRARY_TOOLS
                    )));
                }
                let mut id = tl::new_tool_id();
                while item.get(&id).is_some() {
                    id = tl::new_tool_id();
                }
                let new = LibraryTool {
                    id,
                    version: 1,
                    tool: kept,
                };
                item.tools.push(new.clone());
                new
            }
        };
        let (_, version) = tl::write_tool_library(
            &folder,
            file,
            &item.name,
            &item.tools,
            Some(expected.unwrap_or(item.version)),
        )
        .map_err(invalid)?;
        Ok((stored, version))
    }

    fn cam_default_tools_json(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
    ) -> Result<Value, ModelError> {
        let (_, item) = tool_library(kind, file, project)?;
        let tools: Vec<Value> = tl::default_tools_for(&item)
            .into_iter()
            .map(|d| {
                json!({"id": d.tool.id, "version": d.tool.version, "tool": d.tool.tool,
                       "changes": d.changes, "edited": d.edited})
            })
            .collect();
        Ok(json!({"tools": tools}))
    }

    fn add_cam_default_tools(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        ids: Option<&[String]>,
        expected: Option<u32>,
    ) -> Result<(Vec<String>, Vec<String>, u32), ModelError> {
        let (folder, mut item) = tool_library(kind, file, project)?;
        let offered = tl::default_tools_for(&item);
        if let Some(id) = ids
            .into_iter()
            .flatten()
            .find(|id| !offered.iter().any(|d| d.tool.id == **id))
        {
            return Err(invalid(format!(
                "MitCad's default tools have nothing new for {id} in this library."
            )));
        }
        let (mut added, mut changed) = (Vec::new(), Vec::new());
        for d in offered {
            let id = d.tool.id.clone();
            // (One the user changed is replaced only when it is named.)
            if ids.map_or(d.edited, |ids| !ids.contains(&id)) {
                continue;
            }
            match item.tools.iter_mut().find(|t| t.id == id) {
                Some(slot) => {
                    *slot = d.tool;
                    changed.push(id);
                }
                None => {
                    item.tools.push(d.tool);
                    added.push(id);
                }
            }
        }
        if added.is_empty() && changed.is_empty() {
            return Ok((added, changed, item.version));
        }
        let (_, version) = tl::write_tool_library(
            &folder,
            file,
            &item.name,
            &item.tools,
            Some(expected.unwrap_or(item.version)),
        )
        .map_err(invalid)?;
        Ok((added, changed, version))
    }

    fn delete_cam_tool_library_tool(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        tool_id: &str,
        expected: Option<u32>,
    ) -> Result<u32, ModelError> {
        let (folder, mut item) = tool_library(kind, file, project)?;
        let before = item.tools.len();
        item.tools.retain(|t| t.id != tool_id);
        if item.tools.len() == before {
            return Err(invalid("The tool library has no such tool."));
        }
        let (_, version) = tl::write_tool_library(
            &folder,
            file,
            &item.name,
            &item.tools,
            Some(expected.unwrap_or(item.version)),
        )
        .map_err(invalid)?;
        Ok(version)
    }

    fn add_cam_crib_tool(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        from: &LibraryToolRef,
        number: Option<u32>,
        expected: Option<u32>,
    ) -> Result<(u32, u32), ModelError> {
        let from_kind = library_kind(&from.library)?;
        let (_, source) = tool_library(from_kind, &from.file, project)?;
        let found = source
            .get(&from.tool)
            .ok_or_else(|| invalid("The tool library has no such tool."))?;
        let (folder, item) = crib(kind, machine, project)?;
        let mut kept = as_machine(&item);
        let entry = crib_entry(found, from_kind, &from.file, number.unwrap_or(1).max(1));
        let (placed, left_out) = tool_files::place_tools(&mut kept, vec![entry], &[]);
        let Some(placed) = placed.first() else {
            let reason = left_out
                .first()
                .map_or("it does not fit".to_owned(), |l| l.reason.clone());
            return Err(invalid(format!("The tool is not added: {reason}.")));
        };
        if number.is_some_and(|n| n != placed.to) {
            return Err(invalid(format!(
                "The machine has a tool {} already.",
                number.unwrap_or_default()
            )));
        }
        let (_, version) = library::write_machine_expecting(
            &folder,
            machine,
            &kept,
            Some(expected.unwrap_or(item.version)),
        )
        .map_err(invalid)?;
        Ok((placed.to, version))
    }

    fn cam_crib_groups_json(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let folder = folder(kind, project)?;
        let (machines, _) = library::read_library(kind, &folder);
        let groups: Vec<Value> = crib_groups(&machines)
            .iter()
            .map(|group| {
                let tools: Vec<&CamTool> = group.iter().map(|(_, t)| *t).collect();
                let made = LibraryTool {
                    id: String::new(),
                    version: 1,
                    tool: tl::group_library_tool(&tools),
                };
                let members: Vec<Value> = group
                    .iter()
                    .map(|(m, t)| {
                        let linked = tl::linked_entry(t, &made, kind, "");
                        json!({
                            "machine": machines[*m].id,
                            "machine_name": machines[*m].machine.name,
                            "number": t.number,
                            "name": t.name,
                            "own": linked.own,
                        })
                    })
                    .collect();
                json!({"tool": made.tool, "members": members})
            })
            .collect();
        Ok(json!({"groups": groups}))
    }

    #[allow(clippy::too_many_arguments)]
    fn build_cam_tool_library_from_cribs(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        file: &str,
        name: Option<&str>,
        new: bool,
        groups: &[Vec<CribToolRef>],
        expected: Option<u32>,
    ) -> Result<Value, ModelError> {
        let folder = folder(kind, project)?;
        let (machines, _) = library::read_library(kind, &folder);
        // Every member found, not from a library, in one group only, and
        // each group the same tool.
        let mut seen: Vec<&CribToolRef> = Vec::new();
        let mut found: Vec<Vec<(usize, &CamTool)>> = Vec::new();
        for group in groups {
            if group.is_empty() {
                return Err(invalid("A group of tools is empty."));
            }
            let mut members = Vec::new();
            for r in group {
                if seen.contains(&r) {
                    return Err(invalid(format!(
                        "Tool {} of {} is in two groups.",
                        r.number, r.machine
                    )));
                }
                seen.push(r);
                let m = machines
                    .iter()
                    .position(|m| m.id == r.machine)
                    .ok_or_else(|| invalid(format!("The library has no machine {}.", r.machine)))?;
                let tool = machines[m].tools.get(r.number).ok_or_else(|| {
                    invalid(format!(
                        "The machine {} has no tool {}.",
                        r.machine, r.number
                    ))
                })?;
                if tool.source.is_some() {
                    return Err(invalid(format!(
                        "Tool {} of {} is from a tool library already.",
                        r.number, r.machine
                    )));
                }
                if members.iter().any(|(other, _)| *other == m) {
                    return Err(invalid(format!(
                        "Two tools of {} are in one group: a machine holds a tool once.",
                        r.machine
                    )));
                }
                members.push((m, tool));
            }
            let key = tl::same_tool_key(members[0].1);
            if let Some((m, t)) = members.iter().find(|(_, t)| tl::same_tool_key(t) != key) {
                return Err(invalid(format!(
                    "Tool {} of {} is not the same tool as the rest of its group.",
                    t.number, machines[*m].id
                )));
            }
            found.push(members);
        }
        // The library: made, or the tools added to it.
        let (mut tools, library_name, read_version) = if new {
            let name = name.map(str::trim).unwrap_or_default();
            if name.is_empty() {
                return Err(invalid("A tool library needs a name."));
            }
            (Vec::new(), name.to_owned(), 0)
        } else {
            let (_, item) = tool_library(kind, file, project)?;
            (item.tools, item.name, item.version)
        };
        if tools.len() + found.len() > tl::MAX_LIBRARY_TOOLS {
            return Err(invalid(format!(
                "A standard library holds at most {} tools.",
                tl::MAX_LIBRARY_TOOLS
            )));
        }
        let mut made = Vec::new();
        for members in &found {
            let mut id = tl::new_tool_id();
            while tools.iter().any(|t: &LibraryTool| t.id == id) {
                id = tl::new_tool_id();
            }
            let group: Vec<&CamTool> = members.iter().map(|(_, t)| *t).collect();
            let tool = LibraryTool {
                id,
                version: 1,
                tool: tl::group_library_tool(&group),
            };
            tools.push(tool.clone());
            made.push(tool);
        }
        let (_, version) = tl::write_tool_library(
            &folder,
            file,
            &library_name,
            &tools,
            Some(if new {
                0
            } else {
                expected.unwrap_or(read_version)
            }),
        )
        .map_err(invalid)?;
        // The cribs: each machine written once, its members linked.
        let mut written = Vec::new();
        let mut linked = 0;
        for (m, machine) in machines.iter().enumerate() {
            let mut kept = as_machine(machine);
            let mut changed = false;
            for (members, tool) in found.iter().zip(&made) {
                for (_, entry) in members.iter().filter(|(i, _)| *i == m) {
                    if let Some(slot) = kept
                        .tools
                        .tools
                        .iter_mut()
                        .find(|t| t.number == entry.number)
                    {
                        *slot = tl::linked_entry(entry, tool, kind, file);
                        changed = true;
                        linked += 1;
                    }
                }
            }
            if changed {
                let (_, v) = library::write_machine_expecting(
                    &folder,
                    &machine.id,
                    &kept,
                    Some(machine.version),
                )
                .map_err(invalid)?;
                written.push(json!({"machine": machine.id, "version": v}));
            }
        }
        Ok(json!({
            "file": file,
            "version": version,
            "tools": made.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
            "linked": linked,
            "machines": written,
        }))
    }

    fn cam_crib_changes_json(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
    ) -> Result<Value, ModelError> {
        let (_, item) = crib(kind, machine, project)?;
        let mut cache = Vec::new();
        let tools: Vec<Value> = item
            .tools
            .tools
            .iter()
            .map(|t| {
                let found = source_tool(t, project, &mut cache);
                let (status, changes) = crib_status(t, found);
                json!({
                    "number": t.number,
                    "name": t.name,
                    "status": status,
                    "source": t.source,
                    "library_version": found.map(|f| f.version),
                    "changes": changes,
                })
            })
            .collect();
        Ok(json!({"machine": machine, "version": item.version, "tools": tools}))
    }

    fn update_cam_crib(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        numbers: Option<&[u32]>,
        expected: Option<u32>,
    ) -> Result<(Vec<u32>, u32), ModelError> {
        let (folder, item) = crib(kind, machine, project)?;
        let mut kept = as_machine(&item);
        let mut cache = Vec::new();
        let mut updated = Vec::new();
        if let Some(numbers) = numbers
            && let Some(n) = numbers.iter().find(|n| kept.tools.get(**n).is_none())
        {
            return Err(invalid(format!("The machine has no tool {n}.")));
        }
        for tool in &mut kept.tools.tools {
            if numbers.is_some_and(|n| !n.contains(&tool.number)) {
                continue;
            }
            let found = source_tool(tool, project, &mut cache).cloned();
            let (status, _) = crib_status(tool, found.as_ref());
            match (status, found) {
                (CribStatus::LibraryChanged, Some(found)) => {
                    *tool = tl::updated_entry(tool, &found).map_err(invalid)?;
                    updated.push(tool.number);
                }
                (CribStatus::LibraryToolGone, _) if numbers.is_some() => {
                    return Err(invalid(format!(
                        "Tool {}'s library tool is gone: it cannot be updated.",
                        tool.number
                    )));
                }
                (CribStatus::CribOnly, _) if numbers.is_some() => {
                    return Err(invalid(format!(
                        "Tool {} is not from a tool library.",
                        tool.number
                    )));
                }
                _ => {}
            }
        }
        if updated.is_empty() {
            return Ok((updated, item.version));
        }
        let (_, version) = library::write_machine_expecting(
            &folder,
            machine,
            &kept,
            Some(expected.unwrap_or(item.version)),
        )
        .map_err(invalid)?;
        Ok((updated, version))
    }

    fn cam_crib_back_to_library(
        &self,
        kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        number: u32,
        field: Option<&str>,
        expected: Option<u32>,
    ) -> Result<u32, ModelError> {
        let (folder, item) = crib(kind, machine, project)?;
        let mut kept = as_machine(&item);
        let mut cache = Vec::new();
        let tool = kept
            .tools
            .tools
            .iter_mut()
            .find(|t| t.number == number)
            .ok_or_else(|| invalid(format!("The machine has no tool {number}.")))?;
        let found = source_tool(tool, project, &mut cache)
            .cloned()
            .ok_or_else(|| invalid(format!("Tool {number} has no library tool to follow.")))?;
        let fields: Vec<String> = match field {
            Some(field) => vec![field.to_owned()],
            None => tl::library_differences(tool, &found.tool)
                .into_iter()
                .map(|change| change.field)
                .collect(),
        };
        for field in &fields {
            *tool = tl::entry_back_to_library(tool, &found, field).map_err(invalid)?;
        }
        if field.is_none()
            && let Some(source) = &mut tool.source
        {
            source.version = found.version;
        }
        let (_, version) = library::write_machine_expecting(
            &folder,
            machine,
            &kept,
            Some(expected.unwrap_or(item.version)),
        )
        .map_err(invalid)?;
        Ok(version)
    }

    fn cam_design_tool_changes_json(
        &self,
        machine: &str,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let (design, found) = self.design_crib(machine, project)?;
        let tools: Vec<Value> = design
            .tools
            .tools
            .iter()
            .map(|t| {
                let in_crib = found.as_ref().and_then(|c| c.tools.get(t.number));
                let (status, changes) = match in_crib {
                    None => ("not_in_crib", Vec::new()),
                    Some(c) => match design_changes(t, c) {
                        changes if changes.is_empty() => ("same", changes),
                        changes => ("crib_changed", changes),
                    },
                };
                json!({
                    "number": t.number,
                    "name": t.name,
                    "status": status,
                    "changes": changes,
                    "used_by": self.cam_operations_using(machine, t.number),
                })
            })
            .collect();
        let crib = found
            .as_ref()
            .map(|c| json!({"library": c.library.id(), "id": c.id, "version": c.version}));
        Ok(json!({"machine": machine, "crib": crib, "tools": tools}))
    }

    fn update_cam_design_tools(
        &mut self,
        machine: &str,
        numbers: &[u32],
        field: Option<&str>,
        project: Option<&Path>,
    ) -> Result<Vec<u32>, ModelError> {
        if numbers.is_empty() {
            return Err(invalid("No tool was given."));
        }
        let (mut design, found) = self.design_crib(machine, project)?;
        let crib = found
            .ok_or_else(|| invalid("The machine's library machine is not there to update from."))?;
        let mut updated = Vec::new();
        for n in numbers {
            let from = crib
                .tools
                .get(*n)
                .ok_or_else(|| invalid(format!("The library machine has no tool {n}.")))?;
            if design.tools.get(*n).is_none() && design.tools.tools.len() >= MAX_TOOLS {
                return Err(invalid(format!(
                    "A tool library has at most {MAX_TOOLS} tools."
                )));
            }
            let own = design.tools.get(*n);
            let mut put = match (field, own) {
                (Some(field), Some(now)) => design_tool_back(now, from, field)?,
                (Some(_), None) => {
                    return Err(invalid(format!("The machine has no tool {n}.")));
                }
                (None, _) => from.clone(),
            };
            // The design's own materials' rows are the design's (mitcad#7215).
            if let Some(own) = own {
                put.design_cutting_data = own.design_cutting_data.clone();
            }
            if own != Some(&put) {
                design.tools.put(put);
                updated.push(*n);
            }
        }
        if updated.is_empty() {
            return Ok(updated);
        }
        design.check().map_err(invalid)?;
        let mut cam = self.state().cam.clone();
        if let Some(m) = cam.machines.iter_mut().find(|m| m.id == machine) {
            *m = design;
        }
        self.commit_cam(cam, "Update CAM Tools", updated)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamToolLibrariesOps<K: Kernel> {
    /// The crib a design's machine was copied from, if it is still there.
    fn design_crib(
        &self,
        machine: &str,
        project: Option<&Path>,
    ) -> Result<(CamMachine, Option<LibraryMachine>), ModelError>;

    /// The operations (id and name) of the setups on `machine` that cut
    /// with tool `number` (or follow it, a rest machining).
    fn cam_operations_using(&self, machine: &str, number: u32) -> Vec<Value>;
}

impl<K: Kernel> CamToolLibrariesOps<K> for Document<K> {
    fn design_crib(
        &self,
        machine: &str,
        project: Option<&Path>,
    ) -> Result<(CamMachine, Option<LibraryMachine>), ModelError> {
        let design = self
            .state()
            .cam
            .machines
            .iter()
            .find(|m| m.id == machine)
            .cloned()
            .ok_or_else(|| invalid("The design keeps no such machine."))?;
        let found = design.origin.as_ref().and_then(|o| {
            let kind = CamLibrary::parse(&o.library)?;
            crib(kind, &o.id, project).ok().map(|(_, item)| item)
        });
        Ok((design, found))
    }

    fn cam_operations_using(&self, machine: &str, number: u32) -> Vec<Value> {
        let mut out = Vec::new();
        for setup in self
            .state()
            .cam
            .setups
            .iter()
            .filter(|s| s.machine.as_deref() == Some(machine))
        {
            for op in &setup.operations {
                let rest = matches!(op.kind, OperationKind::Rest { from_tool: Some(n), .. } if n == number);
                if op.tool == number || rest {
                    out.push(json!({"operation": op.id, "name": op.name, "setup": setup.id}));
                }
            }
        }
        out
    }
}

/// A design's tool with one field as its crib has it (absent there: taken
/// away), the rest as the design has it. `other`, what
/// [`design_changes`] lists beside the tool fields: every value that is no
/// tool field.
fn design_tool_back(design: &CamTool, crib: &CamTool, field: &str) -> Result<CamTool, ModelError> {
    let object = |tool: &CamTool| match serde_json::to_value(tool) {
        Ok(Value::Object(o)) => Ok(o),
        Ok(_) => Err(invalid("The tool cannot be read.")),
        Err(e) => Err(invalid(e.to_string())),
    };
    let (mut now, then) = (object(design)?, object(crib)?);
    let fields: Vec<String> = if field == "other" {
        now.keys()
            .chain(then.keys())
            .filter(|k| !tl::OWN_FIELDS.contains(&k.as_str()) && *k != "source" && *k != "own")
            // The design's own materials' rows stay the design's (mitcad#7215).
            .filter(|k| *k != "design_cutting_data")
            .cloned()
            .collect()
    } else if tl::OWN_FIELDS.contains(&field) {
        vec![field.to_owned()]
    } else {
        return Err(invalid(format!("“{field}” is no tool field.")));
    };
    for field in fields {
        match then.get(&field) {
            Some(value) => {
                now.insert(field, value.clone());
            }
            None => {
                now.remove(&field);
            }
        }
    }
    serde_json::from_value(Value::Object(now)).map_err(|e| invalid(e.to_string()))
}

/// The fields where a design's tool differs from its crib's: the tool
/// fields, then anything else (number-level values) as `other`.
fn design_changes(design: &CamTool, crib: &CamTool) -> Vec<tl::FieldChange> {
    let mut changes = tl::differences(design, crib);
    for c in &mut changes {
        c.own = false;
    }
    let strip = |t: &CamTool| {
        let mut v = serde_json::to_value(t).unwrap_or(Value::Null);
        if let Some(o) = v.as_object_mut() {
            for f in tl::OWN_FIELDS {
                o.remove(*f);
            }
            // Where it came from is no value of the tool.
            o.remove("source");
            o.remove("own");
            // A library's tool never has them (mitcad#7215).
            o.remove("design_cutting_data");
        }
        v
    };
    let (a, b) = (strip(design), strip(crib));
    if a != b {
        changes.push(tl::FieldChange {
            field: "other".to_owned(),
            now: a,
            then: b,
            own: false,
        });
    }
    changes
}
