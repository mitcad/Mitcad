// SPDX-License-Identifier: MIT
//! Machines and Tools…' libraries and tool tables in the document
//! (mitcad#2839, GitHub mitcad/Mitcad#902; `docs/cam.md`, "Tool tables
//! and files"):
//!
//! - **The libraries edited in place**: a library's machine read whole
//!   (`cam_library_machine`), written (`cam_library_put`, a new version of
//!   its file; with `new` refused when the library has that id), taken out
//!   (`cam_library_delete`), and one tool put or taken out
//!   (`cam_library_tool_put`, `cam_library_tool_delete`). Only the
//!   library's files change: the design does not, nor the designs that
//!   copied the machine, which keep their own tools and zones.
//! - **Several machines in one step** (`cam_machines_put`): what a bulk
//!   change of the tool table changes (a move between two machines, a
//!   renumber, tools edited together) is one undo step; a tool given
//!   another number (`renumbered`) takes the operations that cut with it
//!   along, so that they keep their cutter. A renumber whose new number an
//!   operation uses that does not follow it is refused: that operation
//!   would silently cut with another tool.
//! - **The operations that use a machine's tools** (`cam_tool_uses`), and
//!   the numbers they use that no tool has (`missing`): the window asks
//!   before taking a used tool away and never hands such a number to
//!   another tool without asking.
//! - **Tools placed and files** (`cam_tools_place`, `cam_tools_read`,
//!   `cam_tools_export`, [`crate::cam::tool_files`]).

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use crate::cam::library::{self, CamLibrary, LibraryMachine};
use crate::cam::tool_files::{self, MAX_TOOL_FILE, ToolRenumber};
use crate::cam::{CamMachine, CamTool, CamToolInput, MAX_MACHINES, MAX_TOOLS, OperationKind};
use crate::kernel::Kernel;

/// A library's machine (`library_kind`, `id`) and its library's folder.
fn library_item(
    library_kind: CamLibrary,
    id: &str,
    project: Option<&Path>,
) -> Result<(PathBuf, LibraryMachine), ModelError> {
    let folder = library::library_folder(library_kind, project).map_err(invalid)?;
    let (found, _) = library::read_library(library_kind, &folder);
    let item = found
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| invalid("The library has no such machine."))?;
    Ok((folder, item))
}

/// A library's machine as the design keeps one, without an origin.
/// A crib entry edited: taken from a standard library, the fields the edit
/// changed become its own unless they are the library tool's again
/// ([`crate::cam::tool_library::edited_entry`]); a tool of the machine only
/// is taken as it is.
fn crib_edit(previous: &CamTool, tool: CamTool, project: Option<&Path>) -> CamTool {
    let Some(source) = &previous.source else {
        return tool;
    };
    let found = CamLibrary::parse(&source.library).and_then(|kind| {
        let folder = library::library_folder(kind, project).ok()?;
        let (libraries, _) = crate::cam::tool_library::read_tool_libraries(kind, &folder);
        libraries
            .into_iter()
            .find(|l| l.id == source.file)
            .and_then(|l| l.get(&source.tool).cloned())
    });
    crate::cam::tool_library::edited_entry(previous, tool, found.as_ref())
}

fn as_machine(item: LibraryMachine) -> CamMachine {
    CamMachine {
        id: item.id,
        machine: item.machine,
        tools: item.tools,
        origin: None,
    }
}

/// Commands and queries of this file, on a document.
pub trait CamToolsCommands<K: Kernel> {
    /// The `cam_library_machine` query: a library's machine whole,
    /// `{library, id, version, path, machine: {id, machine, tools}}`.
    fn cam_library_machine_json(
        &self,
        library_kind: CamLibrary,
        id: &str,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Writes a machine with its tools into a library (`cam_library_put`):
    /// the next version of its file, version 1 of a new one. Checked as
    /// `cam_machine_put` checks it; with `new` refused when the library
    /// has a machine of that id (an import that must not replace one).
    /// The design does not change.
    fn put_cam_library_machine(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        machine: &CamMachine,
        new: bool,
    ) -> Result<(PathBuf, u32), ModelError>;

    /// Takes a machine's file out of a library (`cam_library_delete`); the
    /// designs that copied it keep their copies.
    fn delete_cam_library_machine(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        id: &str,
    ) -> Result<(), ModelError>;

    /// Puts a tool into a library machine's tools
    /// (`cam_library_tool_put`), replacing the one of its number; lengths
    /// with units evaluated as `cam_tool_put` evaluates them. Returns the
    /// tool as kept and the file's new version.
    fn put_cam_library_tool(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        tool: &CamToolInput,
    ) -> Result<(CamTool, u32), ModelError>;

    /// Takes a tool out of a library machine's tools
    /// (`cam_library_tool_delete`); the file's new version.
    fn delete_cam_library_tool(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        number: u32,
    ) -> Result<u32, ModelError>;

    /// Puts several machines into the design as one undo step
    /// (`cam_machines_put`, `Set CAM Machines`), each replacing the one of
    /// its id; the operations on a machine follow its `renumbered` tools
    /// (see the module). The operations that wait for a number of
    /// `take_waiting` (no tool has it) take the tool renumbered to it: the
    /// user was asked. Nothing changes when one is refused.
    fn put_cam_machines(
        &mut self,
        machines: Vec<CamMachine>,
        renumbered: &[ToolRenumber],
        take_waiting: &[u32],
    ) -> Result<(), ModelError>;

    /// The `cam_tool_uses` query: the operations of the setups on the
    /// design's machine `machine` with the tool numbers they use (`role`
    /// `tool`, or `rest_from` for the tool a rest machining follows), and
    /// the numbers they use that no tool of the machine has (`missing`).
    /// A machine the design does not keep (a library's) has none.
    fn cam_tool_uses_json(&self, machine: &str) -> Value;

    /// The `cam_tools_read` query: a tool file read by its path
    /// ([`tool_files::read_tool_file`]), `{kind, machine, tools, skipped,
    /// to_check}`.
    fn cam_tools_read_json(&self, path: &Path) -> Result<Value, ModelError>;

    /// The `cam_tools_place` query: `tools` added to `machine` as they
    /// would be ([`tool_files::place_tools`]), never at a number of
    /// `reserved`; `{machine, placed: [{from, to, name}], left_out:
    /// [{number, name, reason}]}`. Nothing is kept.
    fn cam_tools_place_json(
        &self,
        machine: CamMachine,
        tools: Vec<CamTool>,
        reserved: &[u32],
    ) -> Value;

    /// The `cam_tools_export` query: the text of a file of the machine's
    /// tools (`numbers`, in that order; all when left out): `csv` and
    /// `tsv` tables, a `tools` file, or the `machine` whole as a library
    /// keeps it, with its id and `version`.
    fn cam_tools_export_json(
        &self,
        machine: &CamMachine,
        numbers: Option<&[u32]>,
        format: &str,
        version: u32,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamToolsCommands<K> for Document<K> {
    fn cam_library_machine_json(
        &self,
        library_kind: CamLibrary,
        id: &str,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let (_, item) = library_item(library_kind, id, project)?;
        Ok(json!({
            "library": library_kind.id(),
            "id": item.id,
            "version": item.version,
            "path": item.path.display().to_string(),
            "machine": {"id": item.id, "machine": item.machine, "tools": item.tools},
        }))
    }

    fn put_cam_library_machine(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        machine: &CamMachine,
        new: bool,
    ) -> Result<(PathBuf, u32), ModelError> {
        machine.check().map_err(invalid)?;
        let folder = library::library_folder(library_kind, project).map_err(invalid)?;
        if new && library::has_machine(&folder, &machine.id) {
            return Err(invalid(
                "The library has a machine of that id already: replace it or add it as a copy.",
            ));
        }
        let mut kept = machine.clone();
        kept.origin = None;
        kept.tools.tools.sort_by_key(|t| t.number);
        // Crib entries edited in the whole machine (several tools at once):
        // as one edited alone, when its number and library tool stay.
        if let Ok((_, previous)) = library_item(library_kind, &machine.id, project) {
            for tool in &mut kept.tools.tools {
                if let Some(before) = previous
                    .tools
                    .get(tool.number)
                    .filter(|b| b.source.is_some() && b.source == tool.source && *b != tool)
                {
                    *tool = crib_edit(before, tool.clone(), project);
                }
            }
        }
        library::write_machine(&folder, &kept.id, &kept).map_err(invalid)
    }

    fn delete_cam_library_machine(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        id: &str,
    ) -> Result<(), ModelError> {
        let folder = library::library_folder(library_kind, project).map_err(invalid)?;
        library::remove_machine(&folder, id).map_err(invalid)
    }

    fn put_cam_library_tool(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        tool: &CamToolInput,
    ) -> Result<(CamTool, u32), ModelError> {
        let (folder, item) = library_item(library_kind, machine, project)?;
        let tool = tool.resolve(self.parameters()).map_err(invalid)?;
        crate::cam::tool_fits(&tool, &item.machine).map_err(invalid)?;
        let mut kept = as_machine(item);
        // A crib entry taken from a standard library: the fields the edit
        // changed become its own, unless they are the library's again.
        let tool = match kept.tools.get(tool.number) {
            Some(previous) => crib_edit(previous, tool, project),
            None => tool,
        };
        if kept.tools.get(tool.number).is_none() && kept.tools.tools.len() >= MAX_TOOLS {
            return Err(invalid(format!(
                "A tool library has at most {MAX_TOOLS} tools."
            )));
        }
        kept.tools.put(tool.clone());
        let (_, version) = library::write_machine(&folder, &kept.id, &kept).map_err(invalid)?;
        Ok((tool, version))
    }

    fn delete_cam_library_tool(
        &self,
        library_kind: CamLibrary,
        project: Option<&Path>,
        machine: &str,
        number: u32,
    ) -> Result<u32, ModelError> {
        let (folder, item) = library_item(library_kind, machine, project)?;
        let mut kept = as_machine(item);
        if !kept.tools.remove(number) {
            return Err(invalid(format!("The machine has no tool {number}.")));
        }
        let (_, version) = library::write_machine(&folder, &kept.id, &kept).map_err(invalid)?;
        Ok(version)
    }

    fn put_cam_machines(
        &mut self,
        mut machines: Vec<CamMachine>,
        renumbered: &[ToolRenumber],
        take_waiting: &[u32],
    ) -> Result<(), ModelError> {
        if machines.is_empty() {
            return Err(invalid("No machine was given."));
        }
        // Kept by number, as `cam_tool_put` keeps them.
        for machine in &mut machines {
            machine.tools.tools.sort_by_key(|t| t.number);
        }
        for (i, machine) in machines.iter().enumerate() {
            machine.check().map_err(invalid)?;
            if machines[..i].iter().any(|m| m.id == machine.id) {
                return Err(invalid("The same machine is given twice."));
            }
        }
        // Per machine: old number → new number.
        let mut maps: BTreeMap<&str, BTreeMap<u32, u32>> = BTreeMap::new();
        for r in renumbered {
            let Some(machine) = machines.iter().find(|m| m.id == r.machine) else {
                return Err(invalid(
                    "A renumbered tool's machine is not among the machines given.",
                ));
            };
            if machine.tools.get(r.to).is_none() {
                return Err(invalid(format!(
                    "The machine has no tool {} for a renumbered tool to be.",
                    r.to
                )));
            }
            let map = maps.entry(machine.id.as_str()).or_default();
            if map.contains_key(&r.from) || map.values().any(|to| *to == r.to) {
                return Err(invalid("A tool is renumbered twice."));
            }
            map.insert(r.from, r.to);
        }
        let mut cam = self.state().cam.clone();
        for (id, map) in &maps {
            let froms: BTreeSet<u32> = map.keys().copied().collect();
            for setup in cam
                .setups
                .iter()
                .filter(|s| s.machine.as_deref() == Some(*id))
            {
                for op in &setup.operations {
                    let used = std::iter::once(op.tool).chain(match op.kind {
                        OperationKind::Rest {
                            from_tool: Some(n), ..
                        } => Some(n),
                        _ => None,
                    });
                    for number in used {
                        if !froms.contains(&number)
                            && !take_waiting.contains(&number)
                            && map.values().any(|to| *to == number)
                        {
                            return Err(invalid(
                                "An operation uses a number a renumbered tool would take: it \
                                 would then cut with that tool. Choose other numbers.",
                            ));
                        }
                    }
                }
            }
            for setup in cam
                .setups
                .iter_mut()
                .filter(|s| s.machine.as_deref() == Some(*id))
            {
                for op in &mut setup.operations {
                    if let Some(to) = map.get(&op.tool) {
                        op.tool = *to;
                    }
                    if let OperationKind::Rest {
                        from_tool: Some(n), ..
                    } = &mut op.kind
                        && let Some(to) = map.get(n)
                    {
                        *n = *to;
                    }
                }
            }
        }
        for machine in machines {
            match cam.machines.iter_mut().find(|m| m.id == machine.id) {
                Some(m) => *m = machine,
                None => {
                    if cam.machines.len() >= MAX_MACHINES {
                        return Err(invalid(format!(
                            "A design keeps at most {MAX_MACHINES} machines."
                        )));
                    }
                    cam.machines.push(machine);
                }
            }
        }
        self.commit_cam(cam, "Set CAM Machines", ())
    }

    fn cam_tool_uses_json(&self, machine: &str) -> Value {
        let tools = self
            .state()
            .cam
            .machines
            .iter()
            .find(|m| m.id == machine)
            .map(|m| &m.tools);
        let mut uses = Vec::new();
        let mut missing = BTreeSet::new();
        for setup in self
            .state()
            .cam
            .setups
            .iter()
            .filter(|s| s.machine.as_deref() == Some(machine))
        {
            for op in &setup.operations {
                let rest = match op.kind {
                    OperationKind::Rest {
                        from_tool: Some(n), ..
                    } => Some(n),
                    _ => None,
                };
                for (number, role) in
                    std::iter::once((op.tool, "tool")).chain(rest.map(|n| (n, "rest_from")))
                {
                    let has_tool = tools.is_some_and(|t| t.get(number).is_some());
                    if !has_tool {
                        missing.insert(number);
                    }
                    uses.push(json!({
                        "setup": setup.id,
                        "setup_name": setup.name,
                        "operation": op.id,
                        "name": op.name,
                        "tool": number,
                        "role": role,
                        "has_tool": has_tool,
                    }));
                }
            }
        }
        json!({"machine": machine, "uses": uses, "missing": missing})
    }

    fn cam_tools_read_json(&self, path: &Path) -> Result<Value, ModelError> {
        let size = std::fs::metadata(path)
            .map_err(|_| invalid("The file cannot be read."))?
            .len();
        if size > MAX_TOOL_FILE {
            return Err(invalid("The file is larger than 64 MB."));
        }
        let bytes = std::fs::read(path).map_err(|_| invalid("The file cannot be read."))?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("machine");
        let file = tool_files::read_tool_file(&bytes, stem).map_err(invalid)?;
        Ok(json!({
            "kind": file.kind,
            "machine": file.machine,
            "tools": file.tools,
            "skipped": file.skipped,
            "to_check": file.to_check,
        }))
    }

    fn cam_tools_place_json(
        &self,
        mut machine: CamMachine,
        tools: Vec<CamTool>,
        reserved: &[u32],
    ) -> Value {
        let (placed, left_out) = tool_files::place_tools(&mut machine, tools, reserved);
        json!({"machine": machine, "placed": placed, "left_out": left_out})
    }

    fn cam_tools_export_json(
        &self,
        machine: &CamMachine,
        numbers: Option<&[u32]>,
        format: &str,
        version: u32,
    ) -> Result<Value, ModelError> {
        let text = match format {
            "csv" => tool_files::tools_table(machine, numbers, ','),
            "tsv" => tool_files::tools_table(machine, numbers, '\t'),
            "tools" => tool_files::tools_text(machine, numbers),
            "machine" => library::exported_machine_text(machine, version),
            _ => {
                return Err(invalid(
                    "A tool file is a csv or tsv table, a tools file or a machine file.",
                ));
            }
        };
        Ok(json!({"text": text}))
    }
}
