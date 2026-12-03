// SPDX-License-Identifier: MIT
//! Commands and queries of CAM (mitcad#1013, `mitcad_model::cam`,
//! `document/cam.rs`): setups, their operations, the machines with their
//! tool libraries kept with the design, the machine library's files, the
//! toolpaths computed through the crate `mitcad-cam` and the G-code of a
//! setup. See `commands.md`, "CAM: setups, operations and machines".

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::cam::engine::{self, Units};
use mitcad_model::cam::library::{CamLibrary, EXAMPLES};
use mitcad_model::cam::tool_files::ToolRenumber;
use mitcad_model::cam::{
    CamInput, CamMachine, CamOperationInput, CamSetupInput, CamTool, CamToolInput, SetupRef,
};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum CamCommand {
        "cam_setup_add" => SetupAdd {
            /// The setup's fields; every one has a default.
            #[serde(default)]
            setup: Box<CamSetupInput>,
        },
        "cam_setup_edit" => SetupEdit {
            /// The setup's id or name.
            setup: SetupRef,
            changes: Box<CamSetupInput>,
        },
        "cam_setup_delete" => SetupDelete {
            setup: SetupRef,
        },
        "cam_setup_move" => SetupMove {
            setup: SetupRef,
            index: usize,
        },
        "cam_operation_add" => OperationAdd {
            setup: SetupRef,
            /// `kind` and `tool` needed.
            operation: Box<CamOperationInput>,
            /// Its place in the setup's order; last when left out.
            #[serde(default)]
            index: Option<usize>,
        },
        "cam_operation_edit" => OperationEdit {
            operation: u32,
            changes: Box<CamOperationInput>,
        },
        "cam_operation_delete" => OperationDelete {
            operation: u32,
        },
        "cam_operation_move" => OperationMove {
            operation: u32,
            /// Another setup to move it into; its own when left out.
            #[serde(default)]
            setup: Option<SetupRef>,
            index: usize,
        },
        // A copy of an operation right after it (mitcad#3019).
        "cam_operation_duplicate" => OperationDuplicate {
            operation: u32,
        },
        "cam_machine_put" => MachinePut {
            machine: Box<CamMachine>,
        },
        "cam_machine_delete" => MachineDelete {
            machine: String,
        },
        "cam_tool_put" => ToolPut {
            machine: String,
            tool: Box<CamToolInput>,
        },
        "cam_tool_delete" => ToolDelete {
            machine: String,
            number: u32,
        },
        "cam_generate" => Generate {
            /// Every setup when left out.
            #[serde(default)]
            setup: Option<SetupRef>,
        },
        "cam_machine_from_library" => FromLibrary {
            /// `user` or `project`, or `examples`: one of MitCad's example
            /// machines (mitcad#2901).
            library: String,
            id: String,
            /// The project's folder, for the project's library.
            #[serde(default)]
            project: Option<String>,
            /// The id in the design; the library's when left out.
            #[serde(default)]
            as_id: Option<String>,
        },
        "cam_machine_to_library" => ToLibrary {
            machine: String,
            /// `user` or `project`.
            library: String,
            #[serde(default)]
            project: Option<String>,
            /// The file's id in the library; the machine's when left out.
            #[serde(default)]
            as_id: Option<String>,
        },
        // Posts of the user's own and the program last posted
        // (mitcad#2838, `core/model/src/document/cam/my_post.rs`).
        "cam_my_post_put" => MyPostPut {
            /// The post's id in the design (`my:<id>` names it).
            id: String,
            /// The post as its file holds it (`cam_my_post_template`'s).
            post: Value,
        },
        "cam_my_post_delete" => MyPostDelete {
            id: String,
        },
        "cam_my_post_from_library" => MyPostFromLibrary {
            /// `user` or `project`.
            library: String,
            id: String,
            #[serde(default)]
            project: Option<String>,
        },
        "cam_my_post_to_library" => MyPostToLibrary {
            id: String,
            /// `user` or `project`.
            library: String,
            #[serde(default)]
            project: Option<String>,
        },
        "cam_post_record" => PostRecord {
            setup: SetupRef,
            /// `cam_post`'s `record` with the `text` written and the `date`.
            record: Box<mitcad_model::cam::PostRecord>,
        },
        // Machines and Tools…' libraries edited in place: their files
        // written, the design not changed (no undo step); several machines
        // of the design in one undo step (mitcad#2839).
        "cam_library_put" => LibraryPut {
            /// `user` or `project`.
            library: String,
            #[serde(default)]
            project: Option<String>,
            machine: Box<CamMachine>,
            /// Refused when the library has a machine of its id.
            #[serde(default)]
            new: bool,
        },
        "cam_library_delete" => LibraryDelete {
            library: String,
            #[serde(default)]
            project: Option<String>,
            id: String,
        },
        "cam_library_tool_put" => LibraryToolPut {
            library: String,
            #[serde(default)]
            project: Option<String>,
            /// The library machine's id.
            machine: String,
            tool: Box<CamToolInput>,
        },
        "cam_library_tool_delete" => LibraryToolDelete {
            library: String,
            #[serde(default)]
            project: Option<String>,
            machine: String,
            number: u32,
        },
        "cam_machines_put" => MachinesPut {
            machines: Vec<CamMachine>,
            /// Tools given another number: the operations follow them.
            #[serde(default)]
            renumbered: Vec<ToolRenumber>,
            /// Numbers whose waiting operations (no tool has the number)
            /// take the tool renumbered to it: asked first.
            #[serde(default)]
            take_waiting: Vec<u32>,
        },
    }
}

/// The `cam_setup_work` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetupWorkQuery {
    /// The setup edited; a new one when left out.
    #[serde(default)]
    setup: Option<SetupRef>,
    /// Its fields as `cam_setup_add` or `cam_setup_edit` takes them.
    #[serde(default)]
    changes: Box<CamSetupInput>,
}

/// The `cam_operation_auto` query (mitcad#2813).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OperationAutoQuery {
    /// The setup the operation is in, or goes into.
    setup: SetupRef,
    /// The operation edited; a new one when left out.
    #[serde(default)]
    operation: Option<u32>,
    /// Its fields as `cam_operation_add` or `cam_operation_edit` takes
    /// them (a new one's with its `kind` and `tool`).
    #[serde(default)]
    changes: Box<CamOperationInput>,
}

/// The `cam_contour_outlines` query (mitcad#3018): a Contour's numbered
/// outlines with the arrows that flip one to its other side.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ContourOutlinesQuery {
    /// The setup the operation is in, or goes into.
    setup: SetupRef,
    /// The operation edited; a new one when left out.
    #[serde(default)]
    operation: Option<u32>,
    /// Its fields as `cam_operation_add` or `cam_operation_edit` takes
    /// them (a new one's with its `kind`).
    #[serde(default)]
    changes: Box<CamOperationInput>,
    /// The picks the flipped outlines of `changes` are numbered for, when
    /// the picks changed since: the flips carried onto the new picks.
    #[serde(default)]
    flipped_for: Option<Vec<CamInput>>,
}

/// The `cam_operations` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OperationsQuery {
    setup: SetupRef,
}

/// The `cam_toolpaths` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolpathsQuery {
    setup: SetupRef,
    /// Only these operations (ids); all when left out.
    #[serde(default)]
    operations: Option<Vec<u32>>,
}

/// The `cam_points_path` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PointsPathQuery {
    setup: SetupRef,
    /// A points profile's rows, as a lathe setup's `profiles` keep them.
    points: Vec<mitcad_model::cam::PointsRow>,
}

/// The `cam_post` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PostQuery {
    setup: SetupRef,
    /// Another dialect than the setup's.
    #[serde(default)]
    dialect: Option<String>,
    /// `millimetres` or `inches` in place of the setup's.
    #[serde(default)]
    units: Option<Units>,
    /// Only these operations of the setup (ids, mitcad#2806); the whole
    /// setup when left out.
    #[serde(default)]
    operations: Option<Vec<u32>>,
}

/// The `cam_auto_bottom` query (mitcad#2792): the Bottom an operation's
/// panel would get with Bottom empty.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AutoBottomQuery {
    setup: SetupRef,
    /// The operation's fields, as `cam_operation_add` (a new one, `kind`
    /// needed) or `cam_operation_edit` (with `edited`) takes them.
    operation: Box<CamOperationInput>,
    /// The saved operation the fields change; a new one when left out.
    #[serde(default)]
    edited: Option<u32>,
}

/// The `cam_auto_bottom` query.
pub(super) fn auto_bottom<K: Kernel>(
    doc: &Document<K>,
    query: AutoBottomQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_auto_bottom_json(&query.setup, query.edited, *query.operation)?)
}

/// The `cam_library` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LibraryQuery {
    /// The project's folder, when the design is in one.
    #[serde(default)]
    project: Option<String>,
}

fn library(text: &str) -> Result<CamLibrary, ApiError> {
    CamLibrary::parse(text)
        .ok_or_else(|| ApiError(format!("“{text}” is no machine library: user or project")))
}

/// Runs a CAM command.
pub(super) fn run_cam_command<K: Kernel>(
    doc: &mut Document<K>,
    command: CamCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        CamCommand::SetupAdd { setup } => json!({"setup": doc.add_cam_setup(*setup)?}),
        CamCommand::SetupEdit { setup, changes } => {
            doc.edit_cam_setup(&setup, *changes)?;
            json!({})
        }
        CamCommand::SetupDelete { setup } => {
            doc.delete_cam_setup(&setup)?;
            json!({})
        }
        CamCommand::SetupMove { setup, index } => {
            doc.move_cam_setup(&setup, index)?;
            json!({})
        }
        CamCommand::OperationAdd {
            setup,
            operation,
            index,
        } => json!({"operation": doc.add_cam_operation(&setup, *operation, index)?}),
        CamCommand::OperationEdit { operation, changes } => {
            doc.edit_cam_operation(operation, *changes)?;
            json!({})
        }
        CamCommand::OperationDelete { operation } => {
            doc.delete_cam_operation(operation)?;
            json!({})
        }
        CamCommand::OperationMove {
            operation,
            setup,
            index,
        } => {
            doc.move_cam_operation(operation, setup.as_ref(), index)?;
            json!({})
        }
        CamCommand::OperationDuplicate { operation } => {
            json!({"operation": doc.duplicate_cam_operation(operation)?})
        }
        CamCommand::MachinePut { machine } => {
            let id = machine.id.clone();
            doc.put_cam_machine(*machine)?;
            json!({"machine": id})
        }
        CamCommand::MachineDelete { machine } => {
            doc.delete_cam_machine(&machine)?;
            json!({})
        }
        CamCommand::ToolPut { machine, tool } => {
            json!({"tool": doc.put_cam_tool(&machine, &tool)?})
        }
        CamCommand::ToolDelete { machine, number } => {
            doc.delete_cam_tool(&machine, number)?;
            json!({})
        }
        CamCommand::Generate { setup } => doc.generate_cam(setup.as_ref())?,
        CamCommand::FromLibrary {
            library: from,
            id,
            project,
            as_id,
        } => {
            let id = if from == EXAMPLES {
                doc.copy_cam_example_machine(&id, as_id.as_deref())?
            } else {
                doc.copy_cam_machine_from_library(
                    library(&from)?,
                    &id,
                    project.as_deref().map(Path::new),
                    as_id.as_deref(),
                )?
            };
            json!({"machine": id})
        }
        CamCommand::ToLibrary {
            machine,
            library: to,
            project,
            as_id,
        } => {
            let (path, version) = doc.save_cam_machine_to_library(
                &machine,
                library(&to)?,
                project.as_deref().map(Path::new),
                as_id.as_deref(),
            )?;
            json!({"path": path.display().to_string(), "version": version})
        }
        CamCommand::MyPostPut { id, post } => {
            let (controller, version) = doc.put_cam_my_post(&id, &post)?;
            json!({"controller": controller, "version": version})
        }
        CamCommand::MyPostDelete { id } => {
            doc.delete_cam_my_post(&id)?;
            json!({})
        }
        CamCommand::MyPostFromLibrary {
            library: from,
            id,
            project,
        } => {
            let controller = doc.copy_cam_my_post_from_library(
                library(&from)?,
                &id,
                project.as_deref().map(Path::new),
            )?;
            json!({"controller": controller})
        }
        CamCommand::MyPostToLibrary {
            id,
            library: to,
            project,
        } => {
            let path = doc.save_cam_my_post_to_library(
                &id,
                library(&to)?,
                project.as_deref().map(Path::new),
            )?;
            json!({"path": path.display().to_string()})
        }
        CamCommand::PostRecord { setup, record } => {
            doc.record_cam_post(&setup, *record)?;
            json!({})
        }
        CamCommand::LibraryPut {
            library: to,
            project,
            machine,
            new,
        } => {
            let (path, version) = doc.put_cam_library_machine(
                library(&to)?,
                project.as_deref().map(Path::new),
                &machine,
                new,
            )?;
            json!({"path": path.display().to_string(), "version": version})
        }
        CamCommand::LibraryDelete {
            library: from,
            project,
            id,
        } => {
            doc.delete_cam_library_machine(
                library(&from)?,
                project.as_deref().map(Path::new),
                &id,
            )?;
            json!({})
        }
        CamCommand::LibraryToolPut {
            library: to,
            project,
            machine,
            tool,
        } => {
            let (tool, version) = doc.put_cam_library_tool(
                library(&to)?,
                project.as_deref().map(Path::new),
                &machine,
                &tool,
            )?;
            json!({"tool": tool, "version": version})
        }
        CamCommand::LibraryToolDelete {
            library: from,
            project,
            machine,
            number,
        } => {
            let version = doc.delete_cam_library_tool(
                library(&from)?,
                project.as_deref().map(Path::new),
                &machine,
                number,
            )?;
            json!({"version": version})
        }
        CamCommand::MachinesPut {
            machines,
            renumbered,
            take_waiting,
        } => {
            let ids: Vec<String> = machines.iter().map(|m| m.id.clone()).collect();
            doc.put_cam_machines(machines, &renumbered, &take_waiting)?;
            json!({"machines": ids})
        }
    })
}

/// The `cam_library_machine` query (mitcad#2839).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LibraryMachineQuery {
    /// `user` or `project`, or `examples` (mitcad#2901).
    library: String,
    id: String,
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_library_machine` query: a library's machine whole.
pub(super) fn library_machine<K: Kernel>(
    doc: &Document<K>,
    query: &LibraryMachineQuery,
) -> Result<Value, ApiError> {
    if query.library == EXAMPLES {
        return Ok(doc.cam_example_machine_json(&query.id)?);
    }
    Ok(doc.cam_library_machine_json(
        library(&query.library)?,
        &query.id,
        query.project.as_deref().map(Path::new),
    )?)
}

/// The `cam_tool_uses` query (mitcad#2839).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolUsesQuery {
    /// The design's machine (its id).
    machine: String,
}

/// The `cam_tool_uses` query.
pub(super) fn tool_uses<K: Kernel>(doc: &Document<K>, query: &ToolUsesQuery) -> Value {
    doc.cam_tool_uses_json(&query.machine)
}

/// The `cam_tools_read` query (mitcad#2839).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolsReadQuery {
    /// A tools file, a machine file, a tool library's JSON or `.tools`.
    path: String,
}

/// The `cam_tools_read` query.
pub(super) fn tools_read<K: Kernel>(
    doc: &Document<K>,
    query: &ToolsReadQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_tools_read_json(Path::new(&query.path))?)
}

/// The `cam_tools_place` query (mitcad#2839).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolsPlaceQuery {
    /// The machine the tools go to, whole, as it is now.
    machine: Box<CamMachine>,
    tools: Vec<CamTool>,
    /// Numbers not to give: those operations use that no tool has.
    #[serde(default)]
    reserved: Vec<u32>,
}

/// The `cam_tools_place` query.
pub(super) fn tools_place<K: Kernel>(doc: &Document<K>, query: ToolsPlaceQuery) -> Value {
    doc.cam_tools_place_json(*query.machine, query.tools, &query.reserved)
}

/// The `cam_tools_export` query (mitcad#2839).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolsExportQuery {
    machine: Box<CamMachine>,
    /// The tools, in this order; all when left out.
    #[serde(default)]
    numbers: Option<Vec<u32>>,
    /// `csv`, `tsv`, `tools` or `machine`.
    format: String,
    /// A machine file's version (a library's machine's); 1 when left out.
    #[serde(default)]
    version: Option<u32>,
}

/// The `cam_tools_export` query.
pub(super) fn tools_export<K: Kernel>(
    doc: &Document<K>,
    query: &ToolsExportQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_tools_export_json(
        &query.machine,
        query.numbers.as_deref(),
        &query.format,
        query.version.unwrap_or(1),
    )?)
}

/// The `cam_setup_work` query.
pub(super) fn setup_work<K: Kernel>(
    doc: &Document<K>,
    query: SetupWorkQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_setup_work_json(query.setup.as_ref(), *query.changes)?)
}

/// The `cam_operation_auto` query: what an operation's empty fields work
/// out to (the operation panels' Auto values, mitcad#2813).
pub(super) fn operation_auto<K: Kernel>(
    doc: &Document<K>,
    query: OperationAutoQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_operation_auto_json(&query.setup, query.operation, *query.changes)?)
}

/// The `cam_contour_outlines` query (mitcad#3018): a Contour's numbered
/// outlines, each closed one with an arrow to the side the tool runs on.
pub(super) fn contour_outlines<K: Kernel>(
    doc: &Document<K>,
    query: ContourOutlinesQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_contour_outlines_json(
        &query.setup,
        query.operation,
        *query.changes,
        query.flipped_for,
    )?)
}

/// The `cam_operations` query.
pub(super) fn operations<K: Kernel>(
    doc: &Document<K>,
    query: &OperationsQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_operations_json(&query.setup)?)
}

/// The `cam_toolpaths` query.
pub(super) fn toolpaths<K: Kernel>(
    doc: &Document<K>,
    query: &ToolpathsQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_toolpaths_json(&query.setup, query.operations.as_deref())?)
}

/// The `cam_points_path` query.
pub(super) fn points_path<K: Kernel>(
    doc: &Document<K>,
    query: &PointsPathQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_points_path_json(&query.setup, &query.points)?)
}

/// The `cam_turn_face` query (mitcad#2782): a face picked for Turn
/// Threading, outside or in a bore, on the main spindle or the
/// sub-spindle.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TurnFaceQuery {
    setup: SetupRef,
    input: mitcad_model::cam::CamInput,
    #[serde(default)]
    inside: bool,
    #[serde(default)]
    sub_spindle: bool,
}

/// The `cam_turn_face` query.
pub(super) fn turn_face<K: Kernel>(
    doc: &Document<K>,
    query: &TurnFaceQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_turn_face_json(&query.setup, &query.input, query.inside, query.sub_spindle)?)
}

/// The `cam_post` query.
pub(super) fn post<K: Kernel>(doc: &Document<K>, query: &PostQuery) -> Result<Value, ApiError> {
    Ok(doc.cam_post_json(
        &query.setup,
        query.dialect.as_deref(),
        query.units,
        query.operations.as_deref(),
    )?)
}

/// The `cam_library` query.
pub(super) fn library_json<K: Kernel>(doc: &Document<K>, query: &LibraryQuery) -> Value {
    doc.cam_library_json(query.project.as_deref().map(Path::new))
}

/// The `cam_dialects` query: the dialects MitCad writes, `{id, label,
/// extension}`, the lathe dialects with `lathe: true` (mitcad#1869), then
/// the design's posts of the user's own (`my:<id>`, `my_post: true`,
/// mitcad#2838). A dialect that probes the work zero when the setup asks
/// has `probes_work_zero: true` (mitcad#2880: MillenniumOS and the posts of
/// the user's own with lines for it).
pub(super) fn dialects<K: Kernel>(doc: &Document<K>) -> Value {
    let mut dialects: Vec<Value> = engine::dialects()
        .iter()
        .map(|d| {
            let mut value = json!({"id": d.id(), "label": d.label(), "extension": d.extension()});
            if d.probes_work_zero() {
                value["probes_work_zero"] = json!(true);
            }
            value
        })
        .collect();
    dialects.extend(engine::turning::turning_dialects().iter().map(
        |d| json!({"id": d.id(), "label": d.label(), "extension": d.extension(), "lathe": true}),
    ));
    dialects.extend(doc.cam_my_post_dialects());
    json!({"dialects": dialects})
}

/// The `cam_my_post_template` query (mitcad#2838).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MyPostTemplateQuery {
    /// A built-in dialect's id, or a post of the user's own (`my:<id>`).
    dialect: String,
    /// The copy's name; `My <label>` when left out.
    #[serde(default)]
    name: Option<String>,
}

/// The `cam_my_post_template` query.
pub(super) fn my_post_template<K: Kernel>(
    doc: &Document<K>,
    query: &MyPostTemplateQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_my_post_template_json(&query.dialect, query.name.as_deref())?)
}

/// The `cam_simulate` query (mitcad#1013, phase 3): a setup's program cut
/// out of its stock on a height map, up to a move or to the end.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SimulateQuery {
    setup: SetupRef,
    /// `{operation (id), move (index in its toolpath)}`; the end when left
    /// out.
    #[serde(default)]
    until: Option<mitcad_model::cam::simulate::SimulatePlace>,
    /// Snapshots after these moves.
    #[serde(default)]
    frames: Vec<mitcad_model::cam::simulate::SimulatePlace>,
    /// The grid's step (mm).
    #[serde(default)]
    resolution: Option<f64>,
    /// The most nodes of the grid.
    #[serde(default)]
    max_nodes: Option<usize>,
    /// Thicknesses up to this count as none (mm).
    #[serde(default)]
    tolerance: Option<f64>,
    /// `heights` (the default) or `remaining`.
    #[serde(default)]
    result: mitcad_model::cam::simulate::SimulateResult,
}

/// The `cam_simulate` query.
pub(super) fn simulate<K: Kernel>(
    doc: &Document<K>,
    query: SimulateQuery,
) -> Result<Value, ApiError> {
    let options = mitcad_model::cam::simulate::SimulateOptions {
        until: query.until,
        frames: query.frames,
        resolution: query.resolution,
        max_nodes: query.max_nodes,
        tolerance: query.tolerance,
        result: query.result,
    };
    Ok(doc.cam_simulate_json(&query.setup, &options)?)
}

/// The `cam_tool_shape` query (mitcad#2502): a tool as `cam_tool_put`
/// would keep it, resolved by the same rules, with a turning tool's or
/// boring bar's insert and holder: the back angle, the codes as read and
/// the outline from the controlled point. Nothing is kept.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolShapeQuery {
    tool: Box<CamToolInput>,
}

/// The `cam_tool_shape` query.
pub(super) fn tool_shape<K: Kernel>(
    doc: &Document<K>,
    query: &ToolShapeQuery,
) -> Result<Value, ApiError> {
    use mitcad_model::cam::ToolKind;
    let tool = query.tool.resolve(doc.parameters()).map_err(ApiError)?;
    let (nose_radius, inside) = match tool.shape {
        ToolKind::Turning { nose_radius } => (nose_radius, false),
        ToolKind::Boring { nose_radius } => (nose_radius, true),
        _ => return Ok(json!({"tool": tool})),
    };
    let Some(geometry) = &tool.insert else {
        return Ok(json!({"tool": tool}));
    };
    let insert = if geometry.insert.is_empty() {
        Value::Null
    } else {
        json!(engine::turning::parse_insert(&geometry.insert).map_err(ApiError)?)
    };
    let holder = if geometry.holder.is_empty() {
        Value::Null
    } else {
        json!(engine::turning::parse_holder(&geometry.holder).map_err(ApiError)?)
    };
    Ok(json!({
        "tool": tool,
        "back_angle": geometry.back_angle(),
        "insert": insert,
        "holder": holder,
        "nose_radius_from_code": geometry.typed.nose_radius.is_none() && !geometry.insert.is_empty(),
        "outline": geometry.outline(nose_radius, inside, tool.diameter),
    }))
}

/// The `cam_edge_chain` query (mitcad#3013, Select Chain): the loop of
/// edges round the face beside an edge that is level with a setup's work
/// plane, from the edge, in the placement of the occurrence it was picked
/// in.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EdgeChainQuery {
    setup: SetupRef,
    body: mitcad_model::ids::BodyUid,
    edge: mitcad_model::EdgeName,
    #[serde(default)]
    occurrence: mitcad_model::features::OccurrencePath,
}

/// The `cam_edge_chain` query.
pub(super) fn edge_chain<K: Kernel>(
    doc: &Document<K>,
    query: &EdgeChainQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_edge_chain_json(&query.setup, query.body, &query.edge, &query.occurrence)?)
}
