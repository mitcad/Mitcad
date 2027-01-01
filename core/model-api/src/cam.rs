// SPDX-License-Identifier: MIT
//! Commands and queries of CAM (mitcad#1013, `mitcad_model::cam`,
//! `document/cam.rs`): setups, their operations, the machines with their
//! tool libraries kept with the design, the machine library's files, the
//! toolpaths computed through the crate `mitcad-cam` and the G-code of a
//! setup. See `reference/manufacturing.md`, "CAM: setups, operations and machines".

use mitcad_model_cam::prelude::*;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::ModelError;
use mitcad_model::cam::copied::{self, CopiedOperations, CopiedSetup};
use mitcad_model::cam::engine::{self, Units};
use mitcad_model::cam::library::{CamLibrary, EXAMPLES};
use mitcad_model::cam::places::CamItemKind;
use mitcad_model::cam::tool_library::{CribToolRef, LibraryToolRef};
use mitcad_model::cam::{
    CamInput, CamMachine, CamOperationInput, CamSetupInput, CamTool, CamToolInput, EdgeWay,
    SetupRef, StockMaterial,
};
use mitcad_model::internal::document::library_kind;
use mitcad_model::kernel::Kernel;
use mitcad_model::print_library::ItemKind;
use mitcad_model_cam::cam::simulate::PostGate;
use mitcad_model_cam::cam::templates::{TemplateSource, TemplateToolAnswer};
use mitcad_model_cam::cam::tool_files::ToolRenumber;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum CamCommand {
        "cam_setup_add" => SetupAdd {
            /// The setup's fields; every one has a default.
            #[serde(default)]
            setup: Box<CamSetupInput>,
            /// `base`, `user` or `project`: the setup's `stock_material` is
            /// that library's item, copied in (or the design's copy reused)
            /// in the same undo step (mitcad#7215).
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "cam_setup_edit" => SetupEdit {
            /// The setup's id or name.
            setup: SetupRef,
            changes: Box<CamSetupInput>,
            /// As `cam_setup_add`'s.
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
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
            /// Another setup to move it into with the changes, last there;
            /// its own when left out.
            #[serde(default)]
            setup: Option<SetupRef>,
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
            /// Into another setup (idea C2: Paste); its own when left out.
            #[serde(default)]
            setup: Option<SetupRef>,
            /// Its place there (past the end: last); right after the
            /// operation when left out.
            #[serde(default)]
            index: Option<usize>,
        },
        // Copy and Paste of operations and of a whole setup, in this
        // design or from another one: `copied` is what the other design's
        // `cam_operations` or `cam_setups` gives.
        "cam_operations_paste" => OperationsPaste {
            /// The setup the copies go into.
            setup: SetupRef,
            /// Operations of this design, by their ids.
            #[serde(default)]
            operations: Option<Vec<u32>>,
            /// Operations of another design.
            #[serde(default)]
            copied: Option<Vec<Value>>,
            /// The first one's place there; last when left out.
            #[serde(default)]
            index: Option<usize>,
            /// Put into the design first, as `cam_machine_put` puts it.
            #[serde(default)]
            machine: Option<Box<CamMachine>>,
        },
        "cam_setup_paste" => SetupPaste {
            /// A setup of this design.
            #[serde(default)]
            setup: Option<SetupRef>,
            /// A setup of another design.
            #[serde(default)]
            copied: Option<Value>,
            /// The copy's name; the next free one when left out.
            #[serde(default)]
            name: Option<String>,
            /// Put into the design first, as `cam_machine_put` puts it.
            #[serde(default)]
            machine: Option<Box<CamMachine>>,
        },
        // A mill setup's operations sorted by tool (PT3).
        "cam_setup_sort_by_tool" => SetupSortByTool {
            setup: SetupRef,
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
            /// Only these operations of the setup (idea C3): with every
            /// earlier operation of it, which they may follow; the later ones
            /// are not computed. The whole setup when left out.
            #[serde(default)]
            operations: Option<Vec<u32>>,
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
        // (mitcad#2838, `core/model-cam/src/document/cam/my_post.rs`).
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
        // A body saved as a holder of the user's own into the user's
        // library (TL6b); the design is unchanged.
        "cam_holder_save" => HolderSave {
            body: mitcad_model::ids::BodyUid,
            name: String,
            #[serde(default)]
            deviation: Option<f64>,
            #[serde(default)]
            replace: bool,
            /// The `revision` read of the file it replaces: refused when it
            /// changed since.
            #[serde(default)]
            expected_revision: Option<String>,
            /// `user` or `project`; the user's when left out (mitcad#7226).
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        // Bodies saved as a fixture of the user's library (FX2); the design
        // is unchanged.
        "cam_fixture_save" => FixtureSave {
            /// The bodies, as a setup names them.
            #[serde(default)]
            bodies: Vec<mitcad_model::cam::CamBody>,
            /// With every visible body of components placed: their paths
            /// from the root (uids `O1/O4` or names `Vise:1`).
            #[serde(default)]
            occurrences: Vec<String>,
            name: String,
            #[serde(default)]
            replace: bool,
            /// The `revision` read of the file it replaces: refused when it
            /// changed since.
            #[serde(default)]
            expected_revision: Option<String>,
            /// `user` or `project`; the user's when left out (mitcad#7226).
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        // A library's fixture copied into the design and added
        // to a setup's fixtures (FX2).
        "cam_fixture_insert" => FixtureInsert {
            name: String,
            #[serde(default)]
            setup: Option<SetupRef>,
            /// `user` or `project`; when left out the project's of the name,
            /// else the user's (mitcad#7226).
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        // CAM templates (idea C1): operations or a whole setup saved in the
        // user's library and put into a job.
        "cam_template_save" => TemplateSave {
            name: String,
            #[serde(default)]
            description: String,
            /// A whole setup, with everything in it.
            #[serde(default)]
            setup: Option<SetupRef>,
            /// Or operations of one setup (ids).
            #[serde(default)]
            operations: Vec<u32>,
            /// The id of the template this one replaces, and the version
            /// of it read.
            #[serde(default)]
            replace: Option<String>,
            #[serde(default)]
            version: Option<u32>,
            /// `user` or `project`; the user's when left out (mitcad#7226).
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "cam_template_insert" => TemplateInsert {
            template: String,
            /// The setup the operations go into (a setup's template: none,
            /// it makes its own).
            #[serde(default)]
            setup: Option<SetupRef>,
            /// Their place among its operations; last when left out.
            #[serde(default)]
            index: Option<usize>,
            /// For each template tool the machine has not got the same of:
            /// make it, use another, or leave its operations out.
            #[serde(default)]
            tools: Vec<TemplateToolAnswer>,
            /// `user` or `project`; when left out the project's of the name,
            /// else the user's (mitcad#7226).
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "cam_template_delete" => TemplateDelete {
            template: String,
            /// `user` or `project`; the user's when left out (mitcad#7226).
            #[serde(default)]
            library: Option<String>,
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
            /// The machine's `version` read: refused when it changed since
            /// (mitcad#7226).
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_library_delete" => LibraryDelete {
            library: String,
            #[serde(default)]
            project: Option<String>,
            id: String,
            /// The machine's `version` read: refused when it changed since
            /// (mitcad#7226).
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_library_tool_put" => LibraryToolPut {
            library: String,
            #[serde(default)]
            project: Option<String>,
            /// The library machine's id.
            machine: String,
            tool: Box<CamToolInput>,
            /// The machine's `version` read: refused when it changed since
            /// (mitcad#7226).
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_library_tool_delete" => LibraryToolDelete {
            library: String,
            #[serde(default)]
            project: Option<String>,
            machine: String,
            number: u32,
            /// The machine's `version` read: refused when it changed since
            /// (mitcad#7226).
            #[serde(default)]
            expected_version: Option<u32>,
        },
        // Standard tool libraries and tool cribs: their files written, the
        // design not changed (no undo step); a save may name the version
        // it read (`expected_version`), refused when the file changed since
        // (a folder the shop shares).
        "cam_tool_library_put" => ToolLibraryPut {
            /// `user` or `project`.
            library: String,
            #[serde(default)]
            project: Option<String>,
            /// The library file's id.
            id: String,
            name: String,
            /// A new, empty library (refused when the id is taken); else a
            /// rename.
            #[serde(default)]
            new: bool,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        // The shop's cutting data (calculator C1): the user library's
        // file written, the design not changed; refused when another save
        // came in since `expected_version` was read.
        "cam_cutting_data_put" => CuttingDataPut {
            data: Box<mitcad_model_cam::cam::cutting_data_file::CuttingData>,
            #[serde(default)]
            expected_version: Option<u32>,
            /// `user` or `project`; the user's when left out (mitcad#7226).
            #[serde(default)]
            library: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "cam_tool_library_delete" => ToolLibraryDelete {
            library: String,
            #[serde(default)]
            project: Option<String>,
            id: String,
        },
        "cam_tool_library_tool_put" => ToolLibraryToolPut {
            library: String,
            #[serde(default)]
            project: Option<String>,
            /// The library file's id.
            file: String,
            /// The tool replaced; a new tool when left out.
            #[serde(default)]
            tool_id: Option<String>,
            /// As `cam_tool_put` takes it; its number is not kept.
            tool: Box<CamToolInput>,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_tool_library_tool_delete" => ToolLibraryToolDelete {
            library: String,
            #[serde(default)]
            project: Option<String>,
            file: String,
            tool_id: String,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_default_tools_add" => DefaultToolsAdd {
            library: String,
            #[serde(default)]
            project: Option<String>,
            file: String,
            /// Left out: every tool `cam_default_tools` gives but those
            /// `edited`.
            #[serde(default)]
            tools: Option<Vec<String>>,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_crib_add" => CribAdd {
            /// The crib's library: `user` or `project`.
            library: String,
            #[serde(default)]
            project: Option<String>,
            /// The library machine's id.
            machine: String,
            /// The standard library's tool.
            from: LibraryToolRef,
            /// The next free number when left out.
            #[serde(default)]
            number: Option<u32>,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_crib_update" => CribUpdate {
            library: String,
            #[serde(default)]
            project: Option<String>,
            machine: String,
            /// Every tool whose library changed when left out.
            #[serde(default)]
            numbers: Option<Vec<u32>>,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        "cam_crib_back_to_library" => CribBackToLibrary {
            library: String,
            #[serde(default)]
            project: Option<String>,
            machine: String,
            number: u32,
            /// A tool field (`length`, `holder`, `cutting`...); every
            /// field that differs from the library tool when left out.
            #[serde(default)]
            field: Option<String>,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        // A standard library built from the cribs' tools, each entry
        // linked to its library tool without a value changed.
        "cam_tool_library_from_cribs" => ToolLibraryFromCribs {
            /// The cribs' and the standard library's library: `user` or
            /// `project`.
            library: String,
            #[serde(default)]
            project: Option<String>,
            /// The standard library's file id.
            file: String,
            /// A new library's name (`new`).
            #[serde(default)]
            name: Option<String>,
            /// Makes the file (refused when it is there); else the tools
            /// are added to it.
            #[serde(default)]
            new: bool,
            /// Each group: the same tool in several cribs (`cam_crib_groups`).
            groups: Vec<Vec<CribToolRef>>,
            #[serde(default)]
            expected_version: Option<u32>,
        },
        // The design's tools updated from their crib (one undo step).
        "cam_design_tool_update" => DesignToolUpdate {
            /// The design's machine.
            machine: String,
            numbers: Vec<u32>,
            /// This field of the tools alone (`cam_design_tool_changes`'
            /// `changes`); the whole tools when left out.
            #[serde(default)]
            field: Option<String>,
            #[serde(default)]
            project: Option<String>,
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
        // Edit as Sketch of a V-Carve's typed text (mitcad#5836): the
        // text made a sketch of its own that the operation carves whole.
        "cam_operation_text_to_sketch" => OperationTextToSketch {
            operation: u32,
        },
        // Library items of any kind where they live (mitcad#7226): copied
        // to the other place or beside themselves, renamed, deleted; their
        // files written, the design not changed (no undo step).
        "cam_item_copy" => ItemCopy {
            kind: CamItemKind,
            /// The item's id; a fixture's name.
            id: String,
            /// The library it is in: `user` or `project`; a holder also
            /// `design`, one the design keeps; a machine also `examples`,
            /// one of MitCad's.
            library: String,
            /// The library it is copied to; the same: a duplicate.
            to: String,
            #[serde(default)]
            project: Option<String>,
            /// The copy's name; its own when left out, "Name (2)" beside
            /// itself.
            #[serde(default)]
            name: Option<String>,
            /// Replaces the item of that name there.
            #[serde(default)]
            replace: bool,
            /// The `revision` read of the one replaced.
            #[serde(default)]
            expected_revision: Option<String>,
        },
        "cam_item_rename" => ItemRename {
            /// `holder`, `fixture` or `template`.
            kind: CamItemKind,
            id: String,
            library: String,
            #[serde(default)]
            project: Option<String>,
            name: String,
            #[serde(default)]
            expected_revision: Option<String>,
        },
        "cam_item_delete" => ItemDelete {
            kind: CamItemKind,
            id: String,
            library: String,
            #[serde(default)]
            project: Option<String>,
            #[serde(default)]
            expected_revision: Option<String>,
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
    /// `base`, `user` or `project`: the `stock_material` given is that
    /// library's item, as the commands take it.
    #[serde(default)]
    library: Option<String>,
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_height_of` query: the work Z of a point, a level edge or a
/// flat level face picked for an operation's height.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HeightOfQuery {
    setup: SetupRef,
    at: mitcad_model::features::geom_ref::GeomRef,
    #[serde(default)]
    occurrence: mitcad_model::features::OccurrencePath,
}

/// The `cam_height_of` query.
pub(super) fn height_of<K: Kernel>(
    doc: &Document<K>,
    query: HeightOfQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_height_of_json(&query.setup, &query.at, &query.occurrence)?)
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
    /// The moves and the machine check's findings; false: the number of
    /// moves in place of the list, no findings (mitcad#6622).
    #[serde(default = "with_moves")]
    moves: bool,
}

/// `cam_toolpaths` gives the moves when `moves` is left out.
fn with_moves() -> bool {
    true
}

/// The `cam_holes` query (H1a).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HolesQuery {
    setup: SetupRef,
    /// A drilling whose holes to tell (H1b): the operation edited, with
    /// `changes` (its panel's fields); a new one's `changes` alone.
    #[serde(default)]
    operation: Option<u32>,
    #[serde(default)]
    changes: Option<Box<mitcad_model::cam::CamOperationInput>>,
    /// The drill for the holes (HR1): `tool` in the answer.
    #[serde(default)]
    tool_search: Option<mitcad_model_cam::cam::hole_tools::ToolSearch>,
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
    /// Only these copies of the setup's toolpath patterns, by number as
    /// Skipped Copies counts them (idea B3: cut one part again after a
    /// broken tool); every copy when left out.
    #[serde(default)]
    copies: Option<Vec<u32>>,
    /// Checked first as Simulate checks it (the post gate, H8): with
    /// problems, not written (`blocked`, `checks`). Post Process asks.
    #[serde(default)]
    check: bool,
    /// Written although Simulate finds problems in it (checked too): they
    /// are listed at the program's start. Never the default.
    #[serde(default)]
    write_anyway: bool,
    /// The grid it is checked on (mm), as `cam_playback`'s.
    #[serde(default)]
    resolution: Option<f64>,
    /// The most nodes of that grid, as `cam_playback`'s.
    #[serde(default)]
    max_nodes: Option<usize>,
    /// The operations that run before `operations`, when they are not the
    /// setup's earlier ones: a file of `cam_post_split` (mitcad#8006).
    #[serde(default)]
    after: Option<Vec<u32>>,
}

/// The `cam_post_split` query (Split output by tool, mitcad#8006).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PostSplitQuery {
    setup: SetupRef,
    /// Only these copies of the setup's patterns, as `cam_post` takes them.
    #[serde(default)]
    copies: Option<Vec<u32>>,
}

/// The `cam_post_split` query.
pub(super) fn post_split<K: Kernel>(
    doc: &Document<K>,
    query: &PostSplitQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_post_split_json(&query.setup, query.copies.as_deref())?)
}

/// The `cam_hole_plan` query (Make Hole Operations…, HR2).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HolePlanQuery {
    setup: SetupRef,
    #[serde(flatten)]
    ask: mitcad_model_cam::cam::hole_tools::HolePlanAsk,
}

/// The `cam_hole_plan` query.
pub(super) fn hole_plan<K: Kernel>(
    doc: &Document<K>,
    query: &HolePlanQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_hole_plan_json(&query.setup, &query.ask)?)
}

/// The `cam_setup_sheet` query (idea A9): a setup's sheet for the
/// operator as an HTML page.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetupSheetQuery {
    /// One setup's sheet.
    #[serde(default)]
    setup: Option<SetupRef>,
    /// Several setups' sheet in this order (SS5).
    #[serde(default)]
    setups: Option<Vec<SetupRef>>,
    /// The whole job: every setup in the design's order (SS5).
    #[serde(default)]
    all: bool,
    /// The design's name, to head the page.
    #[serde(default)]
    design: Option<String>,
    /// The design's version `{number, date}`, named on every page
    /// (mitcad#7224); left out, the day the design was last saved.
    #[serde(default)]
    version: Option<mitcad_model_cam::cam::sheet_version::SheetVersion>,
    /// The sheet's words translated: English → shown (SS0).
    #[serde(default)]
    labels: Option<serde_json::Map<String, Value>>,
    /// Places for the setup's pictures the application puts in (SS4).
    #[serde(default)]
    pictures: bool,
    /// The setup whose program was just posted, marked on the sheet (SS5).
    #[serde(default)]
    current: Option<SetupRef>,
}

/// The `cam_setup_sheet` query.
pub(super) fn setup_sheet<K: Kernel>(
    doc: &Document<K>,
    query: &SetupSheetQuery,
) -> Result<Value, ApiError> {
    let setups: Vec<SetupRef> = match (&query.setup, &query.setups, query.all) {
        (Some(one), None, false) => vec![one.clone()],
        (None, Some(list), false) => list.clone(),
        (None, None, true) => doc.cam_setup_refs(),
        _ => {
            return Err(ApiError(
                "Give one of setup, setups or all: true.".to_owned(),
            ));
        }
    };
    Ok(doc.cam_setup_sheet_json(
        &setups,
        query.design.as_deref(),
        query.version.as_ref(),
        query.labels.as_ref(),
        query.pictures,
        query.current.as_ref(),
    )?)
}

/// The `cam_timeline` query: a milling setup's moves with their times.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimelineQuery {
    setup: SetupRef,
    /// Only these operations of the setup (ids), as Post Process writes
    /// them; the whole setup when left out.
    #[serde(default)]
    operations: Option<Vec<u32>>,
}

/// The `cam_timeline` query.
pub(super) fn timeline<K: Kernel>(
    doc: &Document<K>,
    query: &TimelineQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_timeline_json(&query.setup, query.operations.as_deref())?)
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

/// A command's place (mitcad#7226); None when it names none.
fn place(text: Option<&str>) -> Result<Option<CamLibrary>, ApiError> {
    text.map(library).transpose()
}

/// The answer of a command that wrote a machine or a tool library, with
/// what came along into a project's library (`brought`, mitcad#7226).
fn with_brought<K: Kernel>(
    doc: &Document<K>,
    mut answer: Value,
    to: &str,
    kind: CamItemKind,
    id: &str,
    project: Option<&str>,
) -> Result<Value, ApiError> {
    if to == CamLibrary::Project.id() {
        let brought = doc.bring_cam_items(kind, id, project.map(Path::new))?;
        if !brought.is_empty() {
            answer["brought"] = json!(brought);
        }
    }
    Ok(answer)
}

fn library(text: &str) -> Result<CamLibrary, ApiError> {
    CamLibrary::parse(text)
        .ok_or_else(|| ApiError(format!("“{text}” is no machine library: user or project")))
}

/// A command's answer after saving in a tool or machine library: with a
/// `note` when speeds for the design's own materials stayed in the design
/// (mitcad#7215: another design has no such material).
fn library_saved(mut answer: Value, dropped: bool) -> Value {
    if dropped {
        answer["note"] = json!(
            "The speeds for this design's own materials are not saved in the library: they stay in this design."
        );
    }
    answer
}

/// Runs a setup's edit whose Stock Material may be a library's item: that one
/// is copied into the design first (or its copy there is taken), in the same
/// undo step, as `set_component_material` does.
fn with_library_stock<K: Kernel, T>(
    doc: &mut Document<K>,
    mut setup: CamSetupInput,
    library: Option<String>,
    project: Option<String>,
    edit: impl FnOnce(&mut Document<K>, CamSetupInput) -> Result<T, ModelError>,
) -> Result<T, ApiError> {
    let Some(library) = library else {
        return Ok(edit(doc, setup)?);
    };
    let library = library_kind(&library)?;
    let Some(Some(StockMaterial::Material(item))) = setup.stock_material.take() else {
        return Err(ApiError(
            "a library is given with the stock material it has".to_owned(),
        ));
    };
    let libraries = doc.print_libraries(project.as_deref().map(Path::new));
    Ok(doc.as_one_step(|doc| {
        let id = doc.library_item_in_design(&libraries, library, ItemKind::Material, &item)?;
        setup.stock_material = Some(Some(StockMaterial::Material(id)));
        edit(doc, setup)
    })?)
}

/// Runs a CAM command.
pub(super) fn run_cam_command<K: Kernel>(
    doc: &mut Document<K>,
    command: CamCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        CamCommand::SetupAdd {
            setup,
            library,
            project,
        } => {
            let id = with_library_stock(doc, *setup, library, project, |doc, setup| {
                doc.add_cam_setup(setup)
            })?;
            json!({"setup": id})
        }
        CamCommand::SetupEdit {
            setup,
            changes,
            library,
            project,
        } => {
            with_library_stock(doc, *changes, library, project, |doc, changes| {
                doc.edit_cam_setup(&setup, changes)
            })?;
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
        CamCommand::OperationEdit {
            operation,
            setup,
            changes,
        } => {
            doc.edit_cam_operation(operation, setup.as_ref(), *changes)?;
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
        } => doc.move_cam_operation(operation, setup.as_ref(), index)?,
        CamCommand::OperationDuplicate {
            operation,
            setup,
            index,
        } => {
            json!({"operation": doc.duplicate_cam_operation_to(operation, setup.as_ref(), index)?})
        }
        CamCommand::OperationsPaste {
            setup,
            operations,
            copied,
            index,
            machine,
        } => {
            let from = match (operations, copied) {
                (Some(ids), None) => CopiedOperations::Here(ids),
                (None, Some(copied)) => {
                    CopiedOperations::Elsewhere(copied::read_operations(copied).map_err(ApiError)?)
                }
                _ => {
                    return Err(ApiError(
                        "give operations of this design, or copied ones of another".to_owned(),
                    ));
                }
            };
            doc.paste_cam_operations(from, &setup, index, machine.map(|m| *m))?
        }
        CamCommand::SetupPaste {
            setup,
            copied,
            name,
            machine,
        } => {
            let from = match (setup, copied) {
                (Some(setup), None) => CopiedSetup::Here(setup),
                (None, Some(copied)) => {
                    CopiedSetup::Elsewhere(Box::new(copied::read_setup(copied).map_err(ApiError)?))
                }
                _ => {
                    return Err(ApiError(
                        "give a setup of this design, or a copied one of another".to_owned(),
                    ));
                }
            };
            doc.paste_cam_setup(from, name.as_deref(), machine.map(|m| *m))?
        }
        CamCommand::SetupSortByTool { setup } => doc.sort_cam_setup_by_tool(&setup)?,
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
        CamCommand::Generate { setup, operations } => {
            doc.generate_cam_operations(setup.as_ref(), operations.as_deref())?
        }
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
            let dropped = doc.state().cam.machines.iter().any(|m| {
                m.id == machine
                    && m.tools
                        .tools
                        .iter()
                        .any(|tool| !tool.design_cutting_data.is_empty())
            });
            with_brought(
                doc,
                library_saved(
                    json!({"path": path.display().to_string(), "version": version}),
                    dropped,
                ),
                &to,
                CamItemKind::Machine,
                as_id.as_deref().unwrap_or(&machine),
                project.as_deref(),
            )?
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
        CamCommand::HolderSave {
            body,
            name,
            deviation,
            replace,
            expected_revision,
            library: to,
            project,
        } => doc.save_cam_holder(
            body,
            &name,
            deviation,
            LibrarySaveTo {
                library: place(to.as_deref())?.unwrap_or(CamLibrary::User),
                project: project.as_deref().map(Path::new),
                replace,
                expected: expected_revision.as_deref(),
            },
        )?,
        CamCommand::FixtureSave {
            bodies,
            occurrences,
            name,
            replace,
            expected_revision,
            library: to,
            project,
        } => {
            let components = occurrences
                .iter()
                .map(|o| {
                    doc.assembly()
                        .find_path(o.trim())
                        .ok_or_else(|| ApiError(format!("no occurrence path {o}")))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let to = LibrarySaveTo {
                library: place(to.as_deref())?.unwrap_or(CamLibrary::User),
                project: project.as_deref().map(Path::new),
                replace,
                expected: expected_revision.as_deref(),
            };
            doc.save_cam_fixture(&bodies, &components, &name, to)?
        }
        CamCommand::FixtureInsert {
            name,
            setup,
            library: from,
            project,
        } => doc.insert_cam_fixture(
            &name,
            setup.as_ref(),
            place(from.as_deref())?,
            project.as_deref().map(Path::new),
        )?,
        CamCommand::TemplateSave {
            name,
            description,
            setup,
            operations,
            replace,
            version,
            library: to,
            project,
        } => {
            let source = match setup {
                Some(setup) if operations.is_empty() => TemplateSource::Setup(setup),
                None => TemplateSource::Operations(operations),
                Some(_) => {
                    return Err(ApiError("give a setup or operations, not both".to_owned()));
                }
            };
            doc.save_cam_template(
                &source,
                &name,
                &description,
                replace.as_deref(),
                version,
                place(to.as_deref())?.unwrap_or(CamLibrary::User),
                project.as_deref().map(Path::new),
            )?
        }
        CamCommand::TemplateInsert {
            template,
            setup,
            index,
            tools,
            library: from,
            project,
        } => doc.insert_cam_template(
            &template,
            setup.as_ref(),
            index,
            &tools,
            place(from.as_deref())?,
            project.as_deref().map(Path::new),
        )?,
        CamCommand::TemplateDelete {
            template,
            library: from,
            project,
        } => {
            doc.delete_cam_template(
                &template,
                place(from.as_deref())?.unwrap_or(CamLibrary::User),
                project.as_deref().map(Path::new),
            )?;
            json!({})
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
            expected_version,
        } => {
            doc.check_cam_library_version(
                library(&to)?,
                project.as_deref().map(Path::new),
                &machine.id,
                expected_version,
            )?;
            let (path, version) = doc.put_cam_library_machine(
                library(&to)?,
                project.as_deref().map(Path::new),
                &machine,
                new,
            )?;
            with_brought(
                doc,
                json!({"path": path.display().to_string(), "version": version}),
                &to,
                CamItemKind::Machine,
                &machine.id,
                project.as_deref(),
            )?
        }
        CamCommand::LibraryDelete {
            library: from,
            project,
            id,
            expected_version,
        } => {
            doc.check_cam_library_version(
                library(&from)?,
                project.as_deref().map(Path::new),
                &id,
                expected_version,
            )?;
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
            expected_version,
        } => {
            doc.check_cam_library_version(
                library(&to)?,
                project.as_deref().map(Path::new),
                &machine,
                expected_version,
            )?;
            let dropped = tool.has_design_rows();
            let (tool, version) = doc.put_cam_library_tool(
                library(&to)?,
                project.as_deref().map(Path::new),
                &machine,
                &tool,
            )?;
            with_brought(
                doc,
                library_saved(json!({"tool": tool, "version": version}), dropped),
                &to,
                CamItemKind::Machine,
                &machine,
                project.as_deref(),
            )?
        }
        CamCommand::LibraryToolDelete {
            library: from,
            project,
            machine,
            number,
            expected_version,
        } => {
            doc.check_cam_library_version(
                library(&from)?,
                project.as_deref().map(Path::new),
                &machine,
                expected_version,
            )?;
            let version = doc.delete_cam_library_tool(
                library(&from)?,
                project.as_deref().map(Path::new),
                &machine,
                number,
            )?;
            json!({"version": version})
        }
        CamCommand::ToolLibraryPut {
            library: to,
            project,
            id,
            name,
            new,
            expected_version,
        } => {
            let (path, version) = doc.put_cam_tool_library(
                library(&to)?,
                project.as_deref().map(Path::new),
                &id,
                &name,
                new,
                expected_version,
            )?;
            json!({"path": path.display().to_string(), "version": version})
        }
        CamCommand::CuttingDataPut {
            data,
            expected_version,
            library: to,
            project,
        } => doc.put_cam_cutting_data(
            &data,
            expected_version,
            place(to.as_deref())?.unwrap_or(CamLibrary::User),
            project.as_deref().map(Path::new),
        )?,
        CamCommand::ToolLibraryDelete {
            library: from,
            project,
            id,
        } => {
            doc.delete_cam_tool_library(library(&from)?, project.as_deref().map(Path::new), &id)?;
            json!({})
        }
        CamCommand::ToolLibraryToolPut {
            library: to,
            project,
            file,
            tool_id,
            tool,
            expected_version,
        } => {
            let dropped = tool.has_design_rows();
            let (tool, version) = doc.put_cam_tool_library_tool(
                library(&to)?,
                project.as_deref().map(Path::new),
                &file,
                tool_id.as_deref(),
                &tool,
                expected_version,
            )?;
            with_brought(
                doc,
                library_saved(json!({"tool": tool, "version": version}), dropped),
                &to,
                CamItemKind::ToolLibrary,
                &file,
                project.as_deref(),
            )?
        }
        CamCommand::ToolLibraryToolDelete {
            library: from,
            project,
            file,
            tool_id,
            expected_version,
        } => {
            let version = doc.delete_cam_tool_library_tool(
                library(&from)?,
                project.as_deref().map(Path::new),
                &file,
                &tool_id,
                expected_version,
            )?;
            json!({"version": version})
        }
        CamCommand::DefaultToolsAdd {
            library: to,
            project,
            file,
            tools,
            expected_version,
        } => {
            let (added, changed, version) = doc.add_cam_default_tools(
                library(&to)?,
                project.as_deref().map(Path::new),
                &file,
                tools.as_deref(),
                expected_version,
            )?;
            json!({"added": added, "changed": changed, "version": version})
        }
        CamCommand::CribAdd {
            library: to,
            project,
            machine,
            from,
            number,
            expected_version,
        } => {
            let (number, version) = doc.add_cam_crib_tool(
                library(&to)?,
                project.as_deref().map(Path::new),
                &machine,
                &from,
                number,
                expected_version,
            )?;
            with_brought(
                doc,
                json!({"number": number, "version": version}),
                &to,
                CamItemKind::Machine,
                &machine,
                project.as_deref(),
            )?
        }
        CamCommand::CribUpdate {
            library: of,
            project,
            machine,
            numbers,
            expected_version,
        } => {
            let (updated, version) = doc.update_cam_crib(
                library(&of)?,
                project.as_deref().map(Path::new),
                &machine,
                numbers.as_deref(),
                expected_version,
            )?;
            with_brought(
                doc,
                json!({"updated": updated, "version": version}),
                &of,
                CamItemKind::Machine,
                &machine,
                project.as_deref(),
            )?
        }
        CamCommand::CribBackToLibrary {
            library: of,
            project,
            machine,
            number,
            field,
            expected_version,
        } => {
            let version = doc.cam_crib_back_to_library(
                library(&of)?,
                project.as_deref().map(Path::new),
                &machine,
                number,
                field.as_deref(),
                expected_version,
            )?;
            json!({"version": version})
        }
        CamCommand::ToolLibraryFromCribs {
            library: of,
            project,
            file,
            name,
            new,
            groups,
            expected_version,
        } => doc.build_cam_tool_library_from_cribs(
            library(&of)?,
            project.as_deref().map(Path::new),
            &file,
            name.as_deref(),
            new,
            &groups,
            expected_version,
        )?,
        CamCommand::DesignToolUpdate {
            machine,
            numbers,
            field,
            project,
        } => {
            let updated = doc.update_cam_design_tools(
                &machine,
                &numbers,
                field.as_deref(),
                project.as_deref().map(Path::new),
            )?;
            json!({"updated": updated})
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
        CamCommand::OperationTextToSketch { operation } => {
            let (sketch, text) = doc.cam_operation_text_to_sketch(operation)?;
            json!({"sketch": sketch.to_string(), "text": format!("t{}", text.0)})
        }
        CamCommand::ItemCopy {
            kind,
            id,
            library: from,
            to,
            project,
            name,
            replace,
            expected_revision,
        } => {
            let to = CopyTo {
                library: library(&to)?,
                name: name.as_deref(),
                replace,
                expected: expected_revision.as_deref(),
            };
            let project = project.as_deref().map(Path::new);
            if from == "design" && kind == CamItemKind::Holder {
                doc.copy_cam_design_holder(&id, to, project)?
            } else if from == EXAMPLES && kind == CamItemKind::Machine {
                doc.copy_cam_example_machine_to(&id, to, project)?
            } else {
                doc.copy_cam_library_item(kind, library(&from)?, &id, to, project)?
            }
        }
        CamCommand::ItemRename {
            kind,
            id,
            library: of,
            project,
            name,
            expected_revision,
        } => doc.rename_cam_library_item(
            kind,
            library(&of)?,
            &id,
            &name,
            project.as_deref().map(Path::new),
            expected_revision.as_deref(),
        )?,
        CamCommand::ItemDelete {
            kind,
            id,
            library: of,
            project,
            expected_revision,
        } => {
            doc.delete_cam_library_item(
                kind,
                library(&of)?,
                &id,
                project.as_deref().map(Path::new),
                expected_revision.as_deref(),
            )?;
            json!({})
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

/// The `cam_cutting_data` query.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CuttingDataQuery {
    /// `user` or `project`; the user's when left out (mitcad#7226).
    #[serde(default)]
    library: Option<String>,
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_cutting_data` query: the shop's cutting data (calculator C1).
pub(super) fn cutting_data<K: Kernel>(
    doc: &Document<K>,
    query: &CuttingDataQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_cutting_data_json(
        place(query.library.as_deref())?.unwrap_or(CamLibrary::User),
        query.project.as_deref().map(Path::new),
    )?)
}

fn yes() -> bool {
    true
}

/// The `cam_cutters` query (mitcad#7226): the tools a design command's
/// cutter can be taken from.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CuttersQuery {
    /// `router_edge`, `kerf_cuts`, `dogbone` or `mortise_tenon`.
    #[serde(rename = "for")]
    command: CutterFor,
    #[serde(default)]
    project: Option<String>,
    /// The design's machines too; false: the libraries alone.
    #[serde(default = "yes")]
    design: bool,
    /// The libraries too; false: the design's machines alone, no file read.
    #[serde(default = "yes")]
    libraries: bool,
}

/// The `cam_cutters` query.
pub(super) fn cutters<K: Kernel>(doc: &Document<K>, query: &CuttersQuery) -> Value {
    doc.cam_cutters_json(
        query.command,
        query.project.as_deref().map(Path::new),
        query.design,
        query.libraries,
    )
}

/// The `cam_item_uses` query (mitcad#7226): who uses a library's item.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ItemUsesQuery {
    kind: CamItemKind,
    id: String,
    /// `user` or `project`.
    library: String,
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_item_uses` query.
pub(super) fn item_uses<K: Kernel>(
    doc: &Document<K>,
    query: &ItemUsesQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_item_uses_json(
        query.kind,
        library(&query.library)?,
        &query.id,
        query.project.as_deref().map(Path::new),
    )?)
}

/// The `cam_tool_libraries` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolLibrariesQuery {
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_tool_libraries` query: the standard libraries.
pub(super) fn tool_libraries<K: Kernel>(doc: &Document<K>, query: &ToolLibrariesQuery) -> Value {
    doc.cam_tool_libraries_json(query.project.as_deref().map(Path::new))
}

/// The `cam_lathe_code` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LatheCodeQuery {
    code: String,
}

/// The `cam_lathe_code` query: what the code of a grooving, parting or
/// threading tool says; null for a text that is none.
pub(super) fn lathe_code(query: &LatheCodeQuery) -> Value {
    json!({"code": engine::turning::parse_lathe_code(&query.code)})
}

/// The `cam_default_tools` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DefaultToolsQuery {
    /// The copy's library: `user` or `project`.
    library: String,
    #[serde(default)]
    project: Option<String>,
    file: String,
}

/// The `cam_default_tools` query: what a default library's copy lacks.
pub(super) fn default_tools<K: Kernel>(
    doc: &Document<K>,
    query: &DefaultToolsQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_default_tools_json(
        library(&query.library)?,
        query.project.as_deref().map(Path::new),
        &query.file,
    )?)
}

/// The `cam_crib_groups` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CribGroupsQuery {
    /// The cribs' library: `user` or `project`.
    library: String,
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_crib_groups` query: the cribs' tools not from a library,
/// grouped by the same tool.
pub(super) fn crib_groups<K: Kernel>(
    doc: &Document<K>,
    query: &CribGroupsQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_crib_groups_json(
        library(&query.library)?,
        query.project.as_deref().map(Path::new),
    )?)
}

/// The `cam_crib_changes` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CribChangesQuery {
    /// The crib's library: `user` or `project`.
    library: String,
    machine: String,
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_crib_changes` query: each crib entry against its library tool.
pub(super) fn crib_changes<K: Kernel>(
    doc: &Document<K>,
    query: &CribChangesQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_crib_changes_json(
        library(&query.library)?,
        query.project.as_deref().map(Path::new),
        &query.machine,
    )?)
}

/// The `cam_cutting_calculate` query: the speeds and feeds calculator's
/// starting values for a tool's row or an operation (the model's
/// `cutting_calc.rs`).
pub(super) fn cutting_calculate<K: Kernel>(
    doc: &Document<K>,
    query: &mitcad_model_cam::cam::cutting_query::CuttingCalculate,
) -> Result<Value, ApiError> {
    Ok(doc.cam_cutting_calculate_json(query)?)
}

/// The `cam_design_tool_changes` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DesignToolChangesQuery {
    /// The design's machine.
    machine: String,
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_design_tool_changes` query: the design's tools against their
/// crib.
pub(super) fn design_tool_changes<K: Kernel>(
    doc: &Document<K>,
    query: &DesignToolChangesQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_design_tool_changes_json(&query.machine, query.project.as_deref().map(Path::new))?)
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
    let stock = match (&query.library, &query.changes.stock_material) {
        (Some(library), Some(Some(StockMaterial::Material(id)))) => Some((
            library_kind(library)?,
            doc.print_libraries(query.project.as_deref().map(Path::new)),
            id.clone(),
        )),
        _ => None,
    };
    Ok(doc.cam_setup_work_json(
        query.setup.as_ref(),
        *query.changes,
        stock
            .as_ref()
            .map(|(library, libraries, id)| (*library, libraries, id.as_str())),
    )?)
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
    Ok(doc.cam_toolpaths_json(&query.setup, query.operations.as_deref(), query.moves)?)
}

/// The `cam_holes` query (H1a): the holes and bosses of a mill setup's
/// bodies along its Z.
pub(super) fn holes<K: Kernel>(doc: &Document<K>, query: &HolesQuery) -> Result<Value, ApiError> {
    Ok(doc.cam_holes_json(
        &query.setup,
        query.operation,
        query.changes.as_deref().cloned(),
        query.tool_search.as_ref(),
    )?)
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
        query.copies.as_deref(),
        &PostGate {
            check: query.check,
            write_anyway: query.write_anyway,
            resolution: query.resolution,
            max_nodes: query.max_nodes,
            after: query.after.clone(),
        },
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

/// The `cam_my_post_read` query (GitHub #1977).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MyPostReadQuery {
    /// The post file.
    path: String,
    /// Whether it is for a lathe or a mill: the other kind is refused.
    #[serde(default)]
    lathe: Option<bool>,
    /// The project's folder, whose library's ids are taken too.
    #[serde(default)]
    project: Option<String>,
}

/// The `cam_my_post_read` query.
pub(super) fn my_post_read<K: Kernel>(
    doc: &Document<K>,
    query: &MyPostReadQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_my_post_read_json(
        Path::new(&query.path),
        query.lathe,
        query.project.as_deref().map(Path::new),
    )?)
}

/// The `cam_my_post_export` query (GitHub #1977).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MyPostExportQuery {
    /// The design's post, `my:<id>`.
    dialect: String,
}

/// The `cam_my_post_export` query.
pub(super) fn my_post_export<K: Kernel>(
    doc: &Document<K>,
    query: &MyPostExportQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_my_post_export_json(&query.dialect)?)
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
    until: Option<mitcad_model_cam::cam::simulate::SimulatePlace>,
    /// Snapshots after these moves.
    #[serde(default)]
    frames: Vec<mitcad_model_cam::cam::simulate::SimulatePlace>,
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
    result: mitcad_model_cam::cam::simulate::SimulateResult,
    /// Also each operation run on its own from the uncut stock (LK0).
    #[serde(default)]
    alone: bool,
}

/// The `cam_simulate` query.
pub(super) fn simulate<K: Kernel>(
    doc: &Document<K>,
    query: SimulateQuery,
) -> Result<Value, ApiError> {
    let options = mitcad_model_cam::cam::simulate::SimulateOptions {
        until: query.until,
        frames: query.frames,
        resolution: query.resolution,
        max_nodes: query.max_nodes,
        tolerance: query.tolerance,
        result: query.result,
        alone: query.alone,
    };
    Ok(doc.cam_simulate_json(&query.setup, &options)?)
}

/// The `cam_tool_shape` query (mitcad#2502): a tool as `cam_tool_put`
/// would keep it, resolved by the same rules, with a turning tool's or
/// boring bar's insert and holder: the back angle, the codes as read and
/// the outline from the controlled point; the outline of the other lathe
/// tools too. Nothing is kept.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolShapeQuery {
    tool: Box<CamToolInput>,
    /// The project's folder, whose holders come before the user's
    /// (mitcad#7226).
    #[serde(default)]
    project: Option<String>,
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
        // A grooving, parting or threading tool's insert and holder.
        _ if tool.shape.is_turning() => {
            return Ok(json!({"tool": tool, "outline": tool.groove_or_thread_outline()}));
        }
        // A milling tool's revolved outline, from the tip up, and its
        // holder of the holder library above it (TL6a): its picture.
        _ => {
            // A holder of the user's own first (TL6b).
            let (holder, note) =
                doc.cam_tool_holder(&tool, false, query.project.as_deref().map(Path::new));
            return Ok(json!({
                "tool": tool,
                "profile": tool.profile(),
                "tool_holder": holder,
                "holder_note": note,
            }));
        }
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

/// The `cam_tool_bodies` query (simulation S4a): a setup's operations
/// with what the player draws for their tools.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolBodiesQuery {
    pub(super) setup: SetupRef,
}

/// The `cam_table` query (FX1): the table of a setup's machine where
/// Simulate draws it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TableQuery {
    pub(super) setup: SetupRef,
}

/// The `cam_table_from_file` query (FX2): the machine's table a part file
/// makes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TableFromFileQuery {
    pub(super) path: String,
    /// The way that is up in the file: `z`, `y` or `x`.
    #[serde(default)]
    pub(super) up: engine::table::PartUp,
}

/// The `cam_fixtures` query (FX2): a setup's fixtures as Simulate draws
/// them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FixturesQuery {
    pub(super) setup: SetupRef,
}

/// The `cam_fixture_library` query (FX2): the user's fixtures, and with
/// `name` that one's size and bodies.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FixtureLibraryQuery {
    #[serde(default)]
    pub(super) name: Option<String>,
    /// `user` or `project`; both when left out, the project's first
    /// (mitcad#7226).
    #[serde(default)]
    pub(super) library: Option<String>,
    #[serde(default)]
    pub(super) project: Option<String>,
}

/// The `cam_fixture_library` query.
pub(super) fn fixture_library<K: Kernel>(
    doc: &Document<K>,
    query: &FixtureLibraryQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_fixture_library_json(
        query.name.as_deref(),
        place(query.library.as_deref())?,
        query.project.as_deref().map(Path::new),
    )?)
}

/// The `cam_templates` query (idea C1): the user's templates, and with
/// `template` that one's operations and tools.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TemplatesQuery {
    #[serde(default)]
    pub(super) template: Option<String>,
    /// `user` or `project`; both when left out, the project's first
    /// (mitcad#7226).
    #[serde(default)]
    pub(super) library: Option<String>,
    #[serde(default)]
    pub(super) project: Option<String>,
}

/// The `cam_templates` query.
pub(super) fn templates<K: Kernel>(
    doc: &Document<K>,
    query: &TemplatesQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_templates_json(
        query.template.as_deref(),
        place(query.library.as_deref())?,
        query.project.as_deref().map(Path::new),
    )?)
}

/// The `cam_template_plan` query (idea C1): what inserting a template into
/// a setup would do.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TemplatePlanQuery {
    pub(super) template: String,
    #[serde(default)]
    pub(super) setup: Option<SetupRef>,
    /// `user` or `project`; both when left out, the project's first
    /// (mitcad#7226).
    #[serde(default)]
    pub(super) library: Option<String>,
    #[serde(default)]
    pub(super) project: Option<String>,
}

/// The `cam_template_plan` query.
pub(super) fn template_plan<K: Kernel>(
    doc: &Document<K>,
    query: &TemplatePlanQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_template_plan_json(
        &query.template,
        query.setup.as_ref(),
        place(query.library.as_deref())?,
        query.project.as_deref().map(Path::new),
    )?)
}

/// The `cam_holders` query (TL6a): the holder library's common holders,
/// its tapers and nose systems, and the holders of the user's own (`own`,
/// TL6b); with `name`, the holder it names (one of the user's own first).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HoldersQuery {
    #[serde(default)]
    name: Option<String>,
    /// The project's folder, whose holders come before the user's
    /// (mitcad#7226).
    #[serde(default)]
    project: Option<String>,
    /// Lists the holders of a name a nearer place has too (`shadowed`),
    /// each library's with its outline and `revision`.
    #[serde(default)]
    all: bool,
}

/// The `cam_holders` query.
pub(super) fn holders<K: Kernel>(
    doc: &Document<K>,
    query: &HoldersQuery,
) -> Result<Value, ApiError> {
    use engine::holder;
    let given = query.project.as_deref().map(Path::new);
    if let Some(name) = &query.name {
        if let Some(own) = doc.cam_own_holder(name, given) {
            return Ok(json!({"holder": {"name": own.name, "profile": own.outline,
                                        "gauge_length": own.gauge_length, "own": true}}));
        }
        return match holder::library_holder(name) {
            Some(made) => Ok(json!({"holder": made.map_err(ApiError)?})),
            None => Err(ApiError(format!(
                "{} is not a holder of the holder library: name it as taper, system and gauge length, such as BT40-ER32-70.",
                name.trim()
            ))),
        };
    }
    let tapers: Vec<Value> = holder::TAPERS
        .iter()
        .map(|t| {
            let systems: Vec<Value> = t
                .systems
                .iter()
                .filter_map(|name| holder::SYSTEMS.iter().find(|s| s.name == *name))
                .map(
                    |s| json!({"name": s.name, "min_gauge_length": holder::min_gauge_length(t, s)}),
                )
                .collect();
            json!({"name": t.name, "flange_diameter": t.flange_diameter,
                   "flange_height": t.flange_height, "systems": systems})
        })
        .collect();
    // The folder the user's own holders are saved in (Edit Tool's Open
    // Holders Folder), and the project's; null without one.
    let project = doc.cam_project(given);
    let folder = |library| {
        mitcad_model::cam::library::library_folder(library, project.as_deref())
            .ok()
            .map(|f| {
                f.join(mitcad_model::cam::library::HOLDERS_DIR)
                    .display()
                    .to_string()
            })
    };
    Ok(json!({
        "own": doc.cam_own_holders_json(given, query.all),
        "own_folder": folder(CamLibrary::User),
        "project_folder": folder(CamLibrary::Project),
        "holders": holder::standard_holders(),
        "tapers": tapers,
        "systems": holder::SYSTEMS,
        "max_gauge_length": holder::MAX_GAUGE_LENGTH,
    }))
}

/// The `cam_holder_from_body` query (TL6b): the holder a body makes, as
/// Save as Holder… shows it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HolderFromBodyQuery {
    pub(super) body: mitcad_model::ids::BodyUid,
    #[serde(default)]
    pub(super) deviation: Option<f64>,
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
    /// The closed way round the edge at any height when no level face is
    /// beside it: a 3D operation's Boundary.
    #[serde(default)]
    any_height: bool,
}

/// The `cam_edge_path` query: the small edges between the picked ones.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EdgePathQuery {
    setup: SetupRef,
    body: mitcad_model::ids::BodyUid,
    /// The edges picked so far.
    picked: Vec<mitcad_model::EdgeName>,
    /// Those of them that nobody clicked: earlier answers' edges.
    #[serde(default)]
    brought: Vec<mitcad_model::EdgeName>,
    /// The edge clicked; left out: the way that closes the picked ones.
    #[serde(default)]
    to: Option<mitcad_model::EdgeName>,
    /// Only the small edges a click brings, not a way of any length;
    /// without `to` none, only whether the picked ones close.
    #[serde(default)]
    small: bool,
    #[serde(default)]
    occurrence: mitcad_model::features::OccurrencePath,
    /// Edges at any height: a 3D operation's Boundary.
    #[serde(default)]
    any_height: bool,
}

/// The `cam_edge_path` query.
pub(super) fn edge_path<K: Kernel>(
    doc: &Document<K>,
    query: &EdgePathQuery,
) -> Result<Value, ApiError> {
    let how = match (&query.to, query.small) {
        (None, false) => EdgeWay::Close,
        (_, true) => EdgeWay::Between,
        (Some(_), false) => EdgeWay::To,
    };
    Ok(doc.cam_edge_path_json(
        &query.setup,
        query.body,
        &query.occurrence,
        &query.picked,
        &query.brought,
        query.to.as_ref(),
        how,
        query.any_height,
    )?)
}

/// The `cam_edge_chain` query.
pub(super) fn edge_chain<K: Kernel>(
    doc: &Document<K>,
    query: &EdgeChainQuery,
) -> Result<Value, ApiError> {
    Ok(doc.cam_edge_chain_json(
        &query.setup,
        query.body,
        &query.edge,
        &query.occurrence,
        query.any_height,
    )?)
}
