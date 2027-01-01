// SPDX-License-Identifier: MIT
//! C++ bridges: the document for the Qt application and `mitcad-cli`.
//!
//! What it stands on is in crates of their own (mitcad#6633,
//! `docs/architecture.md`, "The bridges' crates"): the model's
//! [`mitcad_model::Kernel`] on the OCCT geometry library
//! (`mitcad-ffi-kernel`), the api's queries and commands compiled for it
//! (`mitcad-ffi-queries`, `mitcad-ffi-commands`) and the imports
//! (`mitcad-ffi-imports`). This crate calls their plain functions, not the
//! api's traits.
//!
//! The application talks to the document with JSON commands and queries
//! (`core/model-api/src/reference/README.md`) and gets geometry as shared `Shape`
//! handles, so a new command needs no change here.

pub use mitcad_ffi_kernel::{kernel, memory};
use mitcad_model_commands::prelude::*;

use mitcad_ffi_commands::Model;
use mitcad_ffi_imports::{
    abandoned_imports, dwg_report_passes, dwg_report_text, dwg_write_test_file, ifc_test_building,
    import_3dm_report_passes, import_3dm_report_text, import_3dm_write_test_file,
    par_report_passes, par_report_text, par_write_test_files, rvt_write_building_test,
    rvt_write_test_file, serp_write_test_file, sldprt_report_passes, sldprt_report_text,
    sldprt_write_test_files, solidcraft_file_check, xt_report_passes, xt_report_text,
    xt_write_test_files,
};

// Background computation (P7).
mod jobs;
// The result store (P7d).
mod result_store;
// Version history (P12b).
mod vcs;
// Comparison of versions (P12c).
mod diff;
// Remote repositories (P12 remote).
mod remote;
// Automatic updates (mitcad#9).
mod update;
// Component libraries (mitcad#64, mitcad#63).
mod libraries;
// A Rust panic's message for the application's crash reports (mitcad#62).
mod panic_note;
// Local and Cloud projects (mitcad#89).
mod projects;
// Live updates (mitcad#89).
mod live;
// Local headless MCP tools (mitcad#124).
mod mcp;
// The AI chat panel's logic (mitcad#947).
mod chat;
use chat::{ChatStream, agent_chat, new_chat_stream};
// A trial package's identity (mitcad#5973).
mod appinfo;

use cxx::SharedPtr;
use mitcad_model::monitor::memory_guard::GuardedWork;
use mitcad_model::{BodyUid, FeatureUid, RegionKey};
use mitcad_model_api::ApiError;

use jobs::{JobControl, new_job_control};
use kernel::{OcctKernel, Shape};
use result_store::{
    DisplayFeed, DisplayMeshWrite, ResultWrites, result_store_clear, result_store_gc,
};
use vcs::{
    Project, create_project_repository, git_repository_root, init_project_history, load_version,
    open_project,
};
// Comparison of versions (P12c).
use diff::diff_documents;
// Remote repositories (P12 remote).
use remote::{
    SyncControl, clone_project, describe_remote, git_info, git_info_at, new_sync_control,
    set_git_program,
};
// Component libraries (mitcad#64).
use libraries::{
    configure_libraries, default_libraries_directory, describe_library, describe_parts,
    library_command,
};
// Local and Cloud projects (mitcad#89).
use projects::{projects_command, projects_command_text};
// Live updates (mitcad#89).
use live::{LiveHub, new_live_hub};
use mcp::{
    LiveMcpSession, build_mcp_bundle, new_live_mcp_session, plan_codex_mcp_config, run_mcp,
    validate_mcp_command, validate_mcp_query, verify_codex_mcp_config,
};
// Live MCP's compact command results and command arrays (mitcad#689).
use mcp::{
    mcp_command_document, mcp_command_hint_query, mcp_command_hints, mcp_entry_failed,
    mcp_recomputed, mcp_snapshot_queries,
};
// Live MCP's references between array entries (mitcad#1897).
use mcp::{mcp_check_refs, mcp_resolve_entry};
// Live MCP's array entries that only set parameters (mitcad#7909).
use mcp::{mcp_parameter_run, mcp_parameter_run_results};
// Live MCP's print libraries with the user's preference (mitcad#2224).
use mcp::mcp_uses_print_library;
// Live MCP's long queries as model jobs (mitcad#2540).
use mcp::mcp_query_job;
// Live MCP's model_import, by path or inline (mitcad#4405).
use mcp::{mcp_import_done, mcp_import_plan};
// The rolled-back features evaluated in the background (mitcad#1267).
mod background;
use background::BackgroundRun;
// Export on Save (mitcad#7241).
mod export_on_save;
use export_on_save::ExportRun;
// The memory guard of model commands (mitcad#1480).
mod command_memory;
use command_memory::guard_command_memory;
// model_render's ray-traced picture on the headless server (mitcad#1489).
use mcp::run_mcp_raytraced;
// The component browser's zip downloads (mitcad#1579).
mod web_downloads;
use web_downloads::{
    OpenZip, copy_web_gltf_resources, zip_extract, zip_list, zip_open, zip_opens, zip_web_extract,
};
// Kernel calls given up by a Cancel or the time limit (mitcad#1917).
use kernel::abandon::bridge::{
    kernel_time_limit, set_kernel_time_limit, set_test_boolean_hang, set_test_kernel_hang,
};
// MitCad Cloud projects (mitcad#1957).
mod cloud;
use cloud::{cloud_command, cloud_set_app_version, cloud_test_server};
// Edit in Place: a linked component edited inside its holder (mitcad#2321).
mod edit_in_place;
use edit_in_place::{begin_edit_in_place, finish_edit_in_place, in_place_target};
// What a tutorial's page reads of its design (mitcad#2371).
mod tutorial_bridge;
use tutorial_bridge::tutorial_query;
// The view's display normals of mesh bodies (mitcad#2795; a bridge of its
// own, mitcad_bridge/mesh_shading.h).
mod mesh_shading;
// What the view shows, in groups that no view can show together
// (mitcad#7093; a bridge of its own, mitcad_bridge/view_groups.h).
mod view_groups;
// The conversation saved with a design (mitcad#3289).
mod conversation;
// Export Drawing Pack: a project's deliverables in one run (mitcad#3493).
mod pack;
use pack::pack_file_names;
// The command line tool's saves draw a design's missing preview
// (mitcad#5009).
mod drawn_preview;
// The state a recovery copy is written from (mitcad#5863).
mod recovery_state;
use recovery_state::RecoveryState;
// The free memory given back after a large selection (mitcad#6488).
mod selection_memory;
use selection_memory::give_back_selection_memory;

#[cxx::bridge(namespace = "mitcad")]
mod ffi {
    unsafe extern "C++" {
        include!("mitcad/geometry/shape.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        include!("bridge/shape.hpp");
        #[namespace = "mitcad::bridge"]
        type ShapeList = crate::kernel::shape::ffi::ShapeList;
    }

    extern "Rust" {
        type Document;

        /// Serves local MCP tools on stdin/stdout within the workspace,
        /// its model commands under the memory guard (mitcad#1480) with a
        /// limit of their own in MiB (0: the process's limits only).
        fn run_mcp(workspace: &str, read_only: bool, memory_limit_mib: f64) -> Result<()>;
        /// Model commands (not imports) of this process run under the
        /// memory guard from now on (mitcad#1480): one that would run the
        /// process out of memory stops with an error that says so and
        /// changes nothing. `limit_mib`: a limit of their own beside the
        /// process's limits (0 for none).
        fn guard_command_memory(limit_mib: f64);
        /// The processor time every thread of this process has used so
        /// far, in milliseconds; negative on a system without that clock
        /// (mitcad#7559: mitcad-cli's stage lines).
        fn process_cpu_ms() -> f64;
        /// Plan a preserving local assistant configuration edit; no filesystem IO.
        /// `leading`: a JSON array of the bridge's arguments before
        /// `mcp --connect` (`["cli"]` for an AppImage, mitcad#1170), or empty.
        fn plan_codex_mcp_config(
            current: &str,
            bridge: &str,
            leading: &str,
            replace_existing: bool,
        ) -> String;
        fn verify_codex_mcp_config(
            before: &str,
            after: &str,
            bridge: &str,
            leading: &str,
        ) -> String;
        /// Build an MCP bundle containing the installed native launcher.
        fn build_mcp_bundle(manifest: &str, launcher_path: &str) -> Result<Vec<u8>>;

        /// Live MCP protocol only; the application owns and dispatches tools.
        type LiveMcpSession;
        fn new_live_mcp_session() -> Box<LiveMcpSession>;
        /// Serialized protocol response/null, or a tool and its arguments.
        fn prepare_mcp(self: &mut LiveMcpSession, message: &str) -> Result<String>;
        /// Complete the pending tool without changing protocol ownership.
        fn finish_mcp(self: &mut LiveMcpSession, value: &str, is_error: bool) -> Result<String>;
        fn validate_mcp_command(request: &str) -> Result<()>;
        fn validate_mcp_features(self: &Document) -> Result<()>;
        /// With `print_libraries` (Preferences › AI Assistants, mitcad#2224)
        /// the print libraries' commands too, bound to `project` (the
        /// design's project folder, empty for none); the command to run.
        fn validate_mcp_document_command(
            self: &Document,
            request: &str,
            print_libraries: bool,
            project: &str,
        ) -> Result<String>;
        /// An MCP command with its selections by geometry turned into
        /// names (mitcad#1587), right before it runs.
        fn mcp_resolve_command(self: &Document, request: &str) -> Result<String>;
        /// An MCP command result with which edges of its failed fillets
        /// or chamfers fail alone (mitcad#1587); not tried once the
        /// request, `spent_ms` long before, has taken too long
        /// (mitcad#7909).
        fn mcp_diagnose_dressups(
            self: &mut Document,
            result: &str,
            spent_ms: u64,
        ) -> Result<String>;
        /// The query to run; with `print_libraries` (mitcad#2224) the print
        /// libraries' queries too, bound to `project`.
        fn validate_mcp_query(
            request: &str,
            print_libraries: bool,
            project: &str,
        ) -> Result<String>;
        /// Live MCP's command results, arrays and export (mitcad#689).
        fn mcp_snapshot_queries(after: bool, before: &str) -> String;
        fn mcp_command_document(
            mode: &str,
            before: &str,
            after: &str,
            times: &str,
        ) -> Result<String>;
        fn mcp_command_hint_query(
            commands: &str,
            results: &str,
            before: &str,
            after: &str,
        ) -> Result<String>;
        fn mcp_command_hints(review: &str) -> Result<String>;
        fn mcp_entry_failed(result: &str) -> bool;
        fn mcp_recomputed(result: &str) -> bool;
        /// Live MCP's references between array entries (mitcad#1897):
        /// why the names and references refuse the array before any entry
        /// runs (`{"entry", "error"}`, or `{}`), and an entry as it runs,
        /// its references replaced by the earlier entries' results.
        fn mcp_check_refs(entries: &str) -> Result<String>;
        fn mcp_resolve_entry(entries: &str, index: usize, results: &str) -> Result<String>;
        /// Live MCP's array entries that only set parameters, set with
        /// one rebuild (mitcad#7909): how many from `from` on and the
        /// command for them (`{"count", "command"}`, or `{}`), and
        /// their own results from its answer, empty where they have to
        /// run one by one.
        fn mcp_parameter_run(entries: &str, from: usize) -> Result<String>;
        fn mcp_parameter_run_results(answer: &str) -> Result<String>;
        fn mcp_export_plan(
            self: &Document,
            arguments: &str,
            path: &str,
            title: &str,
            design_folder: &str,
        ) -> Result<String>;
        /// `overwrite`: existing sheet files are replaced (mitcad#1569).
        fn mcp_export_drawing(self: &Document, command: &str, overwrite: bool) -> Result<String>;
        /// The live server's model_render (mitcad#1487): the headless
        /// server's picture of the design; `path` empty for none.
        fn mcp_render(
            self: &Document,
            arguments: &str,
            document: &str,
            path: &str,
        ) -> Result<String>;
        /// Comments for agents (mitcad#1119): the live comments resource
        /// (the notification to send, or empty) and the resolve policy.
        fn set_mcp_comments(self: &mut LiveMcpSession, comments: &str) -> Result<String>;
        fn set_mcp_comment_policy(self: &mut LiveMcpSession, may_resolve: bool);
        /// Preferences › AI Assistants › Agents may use my print libraries
        /// (mitcad#2224): off, their queries and commands are refused.
        fn set_mcp_print_library_policy(self: &mut LiveMcpSession, allowed: bool);
        /// Whether a command uses the print libraries (mitcad#2224).
        fn mcp_uses_print_library(request: &str) -> bool;
        /// The name of a live query that runs as a model job (mitcad#2540),
        /// empty for one read inline.
        fn mcp_query_job(request: &str) -> String;
        /// Guided tutorials (mitcad#2012): the live guide step resource (the
        /// notification to send, or empty).
        fn set_mcp_guide(self: &mut LiveMcpSession, state: &str) -> Result<String>;
        /// Live MCP's input tools (mitcad#1735): ui_click, ui_type and
        /// ui_dialog listed and accepted, only in a run started with
        /// --mcp-folder and never for the chat's own connection.
        fn set_mcp_input_tools(self: &mut LiveMcpSession, allowed: bool);
        /// MitCad Cloud available (mitcad#3221): off, the tools that exist
        /// only for it (cloud_publish_suggest) are neither listed nor
        /// accepted, as unknown tools.
        fn set_mcp_cloud_tools(self: &mut LiveMcpSession, available: bool);
        /// Scene-aware navigation (mitcad#3224): the live camera resource,
        /// given at most once per drawn frame (the notification to send, or
        /// empty).
        fn set_mcp_camera(self: &mut LiveMcpSession, state: &str) -> Result<String>;
        /// The working context for controllers (mitcad#4989): the live
        /// resource mitcad://ui-context, the tab and the sketch editing of
        /// the design the client uses (the notification to send, or empty).
        fn set_mcp_ui_context(self: &mut LiveMcpSession, state: &str) -> Result<String>;
        /// Live model_import (mitcad#4405): the call checked; for a path
        /// `{"path", "extensions", "command"}` (the application checks the
        /// path against its folders for designs and puts it into the
        /// import_file `command`), for bytes sent inline
        /// `{"temporary", "filename", "command"}`: the bytes written to a
        /// private file, which mcp_import_done removes after the import.
        fn mcp_import_plan(arguments: &str) -> Result<String>;
        fn mcp_import_done(temporary: &str);

        fn new_document() -> Box<Document>;
        /// The steps of a script that build its design without the solves
        /// of its simulation studies (mitcad-cli export-script --check);
        /// empty when it solves nothing.
        fn unsolved_script(json: &str) -> Result<String>;
        /// A new, empty design: Root and an empty component Component1,
        /// active, both with the general defaults (mitcad#220, mitcad#421).
        fn new_design_document() -> Box<Document>;
        /// A new, empty design as new_design_document, in the length unit
        /// named (`mm`, `cm`, `m`, `in`, `ft`, as set_units reads it;
        /// mitcad#1036): no undo step, not modified.
        fn new_design_document_in(unit: &str) -> Result<Box<Document>>;
        fn new_design_document_from_preset(unit: &str, preset: &str) -> Result<Box<Document>>;
        /// A new, empty design as new_design_document_from_preset (an
        /// empty `preset` is hybrid) with `sketch_display` as its sketch
        /// display (mitcad#3618: the preferences for new designs, a JSON
        /// object of the file's fields `sketch_length_decimals`,
        /// `sketch_length_trim`, `sketch_angle_decimals`,
        /// `sketch_angle_trim`; empty: as before) and, when `ground_first`
        /// (mitcad#6033, Preferences › Design › Ground first component),
        /// its Component1:1 grounded: no undo step, not modified. With
        /// `material` (mitcad#6570, Preferences › Design › Default
        /// material: `mitcad/<id>` or `user/<id>`; empty or
        /// `mitcad/steel`: none) that material is its root's default, a
        /// library's one copied in; an error when it is not found.
        fn new_design_document_with(
            unit: &str,
            preset: &str,
            sketch_display: &str,
            ground_first: bool,
            material: &str,
        ) -> Result<Box<Document>>;
        /// Why new designs cannot start with the material `key` names
        /// (mitcad#6570; for the log), as it was deleted from My library;
        /// empty when they can.
        fn new_design_material_problem(key: &str) -> String;
        /// The preset of the design in the file at `path` (mitcad#3547:
        /// the design lists' icons), read from its saved policies and
        /// structure without loading it: `hybrid`, `assembly`, `part`, or
        /// empty for a custom layout; an error when the file cannot be read
        /// or is no design file. Nothing is computed; for any thread.
        fn design_preset_of_file(path: &str) -> Result<String>;
        /// The user's own design presets (mitcad#4973): a JSON list of
        /// {`name`, `policy`}, which every document and project command of
        /// the process then knows by name (set_policy's and new_design's
        /// `preset`, the new designs' presets). An error, nothing changed,
        /// when the list is not valid.
        fn set_own_design_presets(json: &str) -> Result<()>;
        /// The user's own design presets as saved, read at the start
        /// (mitcad#5953): as `set_own_design_presets`, but a preset whose
        /// name a built-in preset has taken since (Drawing, Drawing Only)
        /// is kept as `<name> (own)` instead of refusing the list. Returns
        /// `{"renamed": [{"from", "to"}]}`, which the application saves
        /// back and says once.
        fn read_own_design_presets(json: &str) -> Result<String>;
        /// Gives the document the design policy of the project the file or
        /// folder at `path` is in, none outside a project (mitcad#4973):
        /// after Save As, a new design in a project and a change of the
        /// project's settings (opening a design file does it by itself).
        /// Returns the project_policy query's answer.
        fn use_project_policy(self: &mut Document, path: &str) -> Result<String>;
        /// The temperature unit the user prefers, `C` or `F` (mitcad#1213):
        /// every temperature of materials shown follows it (parts lists and
        /// bills of materials too, and the queries that are given none).
        fn set_temperature_unit(unit: &str) -> Result<()>;
        /// Preferences › Sketch › Hide a sketch when a feature uses it
        /// (mitcad#2393, mitcad#3414): `none`, `all` (at start) or
        /// `non_construction`. With `none` every document's `command`
        /// keeps a shown planar sketch shown when a feature first uses
        /// it (its light bulb set in the command's undo step), with
        /// `non_construction` while construction features are all that
        /// use it; a file's import is not affected. For the whole
        /// process, at start and when the preference changes; another
        /// value is taken as `all`, the default.
        fn set_used_sketch_hiding(mode: &str);
        /// The value set_used_sketch_hiding set last (`all` at start).
        fn used_sketch_hiding() -> String;
        /// Preferences › Design › Ground first component (mitcad#6033):
        /// when on, every document's `command` that places a component in
        /// the root while the root holds no other occurrence grounds that
        /// first occurrence in its undo step; a file's import and the
        /// Build tab's commands (mitcad#6108) are not affected. For the
        /// whole process, at start and when the preference changes; off at
        /// start.
        fn set_ground_first_component(on: bool);
        /// A 60 x 40 x 20 mm block (Sketch1, Extrude1), used by tests.
        fn new_demo_document() -> Box<Document>;
        /// Reads a design file (.mitcad JSON, version 1, 2 or 3; the
        /// B-rep references of version 3 stay unresolved). Nothing is
        /// computed until a `recompute` command.
        fn load_document(json: &str) -> Result<Box<Document>>;
        /// The design file of the document as a single file (version 2,
        /// B-rep data inside).
        fn to_json(self: &Document) -> String;
        /// The design file with the timeline marker at `marker`: what an
        /// edit that rolled the marker back will restore (autosave, P8).
        fn to_json_with_marker(self: &Document, marker: usize) -> String;

        /// Runs a JSON command (or an array of them); returns its result.
        fn command(self: &mut Document, json: &str) -> Result<String>;
        /// Answers a JSON query.
        fn query(self: &Document, json: &str) -> Result<String>;
        /// Evaluates an add_feature or edit_feature command without
        /// committing it; see preview_body_shape and preview_tool_shape.
        fn preview(self: &mut Document, json: &str) -> Result<String>;
        fn clear_preview(self: &mut Document);
        /// Runs a script of commands and expectations (mitcad-cli run);
        /// returns what its commands report beside the design, a line
        /// each ("Plates: Body1 moved from one to two (count 2)" for an
        /// item a place_on_plate took off another plate, mitcad#1595),
        /// empty without one.
        fn run_script(self: &mut Document, json: &str) -> Result<String>;
        /// Runs a script as run_script does; returns how long each step
        /// took, a line "Timing steps[i] <name>: <ms> ms" per step
        /// (mitcad-cli run --timings), then run_script's lines.
        fn run_script_timings(self: &mut Document, json: &str) -> Result<String>;
        /// Runs a script as run_script (with `timings`, run_script_timings)
        /// does and returns two texts (mitcad-cli run --answers,
        /// mitcad#4331): what that function returns, and each step's
        /// answer in the order of the steps as a JSON array (a command's,
        /// a preview's or a query's result, null for a comment or an
        /// expectation).
        fn run_script_answers(
            self: &mut Document,
            json: &str,
            timings: bool,
        ) -> Result<Vec<String>>;
        /// The design's timeline as a script (mitcad-cli export-script,
        /// mitcad#2245), up to `upto` ("marker", a feature's uid or name;
        /// empty: every feature). Without `path` the script itself; with
        /// it the script is written there and the text says how many
        /// features it has, with an "Omitted: ..." line for each kind of
        /// thing a replay does not make again.
        fn export_script(self: &Document, upto: &str, path: &str) -> Result<String>;
        /// Exports the timeline as a script, replays it on a new document
        /// and compares the two (mitcad-cli export-script --check):
        /// "Round trip: ..." when they are the same, "Skipped: ..." when
        /// the script leaves features out; an error at the first
        /// difference.
        fn script_round_trip(self: &Document) -> Result<String>;
        /// The timeline and the bodies with their measurements, as text or
        /// JSON.
        fn report(self: &Document, json: bool) -> Result<String>;

        /// Shape of a body at the timeline marker, or null.
        fn body_shape(self: &Document, uid: &str) -> SharedPtr<Shape>;
        /// Shape of a body as a feature found it, before the feature, from
        /// the last recompute (mitcad#7005: what the feature picked on it,
        /// also where the feature or a later one took it away); null when
        /// the body was not there yet.
        fn body_shape_before(self: &Document, feature: &str, uid: &str) -> SharedPtr<Shape>;
        /// The face of an evaluated profile region, or null: the region a
        /// reference with the key means (the best match when the key changed
        /// with the sketch, as features find it).
        fn profile_shape(self: &Document, sketch: &str, region: &str) -> SharedPtr<Shape>;
        /// What profile_shape builds its face from (the sketch's frame and
        /// the region's pieces), hashed: the same while the face would be,
        /// empty when there is no such region. The app keeps the faces it
        /// built by it (mitcad#2719).
        fn profile_stamp(self: &Document, sketch: &str, region: &str) -> String;
        /// A body after the previewed command, or null.
        fn preview_body_shape(self: &Document, uid: &str) -> SharedPtr<Shape>;
        /// The tool body of the previewed feature, or null.
        fn preview_tool_shape(self: &Document) -> SharedPtr<Shape>;
        /// What the previewed command removes of a body (mitcad#6251):
        /// entry `index` of its report's `removed_material`, in the
        /// coordinates of the body's component; null when there is none.
        fn preview_removed_shape(self: &Document, index: usize) -> SharedPtr<Shape>;

        // Construction geometry and analysis (F5).
        /// Answers an analysis query (properties, measure, interference,
        /// section, compare_step, datums) as text or pretty JSON.
        fn analysis(self: &Document, query: &str, json: bool) -> Result<String>;
        /// A shape for display: a datum, a section, a clipped body or the
        /// overlap of two bodies (reference/assemblies.md); null when there is none.
        fn analysis_shape(self: &Document, request: &str) -> Result<SharedPtr<Shape>>;
        /// Several bodies clipped at one plane, as the `clip` shape clips
        /// each, worked out together on all cores (reference/assemblies.md,
        /// `analysis_clips`; mitcad#438).
        fn analysis_clips(self: &Document, request: &str) -> Result<Box<ClippedBodies>>;
        /// `analysis_clips`' results, one per body in the request's order.
        type ClippedBodies;
        fn count(self: &ClippedBodies) -> usize;
        /// The clipped body (the body's own shape when the plane leaves it
        /// whole); null when its clip failed.
        fn shape(self: &ClippedBodies, index: usize) -> SharedPtr<Shape>;
        /// Why its clip failed; empty when it did not.
        fn error(self: &ClippedBodies, index: usize) -> String;
        // Section Analysis off the UI thread (mitcad#438): prepared from
        // the document while it is idle, worked out without it on another
        // thread. What they hold of the bodies is detached from them: a
        // copy sharing no sub-shape with a body the plane may reach, the
        // body itself (only its kept box read) for one it passes. The
        // geometry stops when the running thread's operations are told to
        // (geometry/cancel.hpp).
        /// `analysis_clips` prepared (its request).
        fn prepare_clips(self: &Document, request: &str) -> Result<Box<PreparedClips>>;
        type PreparedClips;
        /// The clips: what is left of each detached copy (the copy when
        /// the clip leaves it whole), the body itself when the plane
        /// passes it and keeps it.
        fn run(self: &PreparedClips) -> Box<ClippedBodies>;
        /// The shape body `index`'s clip reads; null for a body with an
        /// error.
        fn input(self: &PreparedClips, index: usize) -> SharedPtr<Shape>;
        /// Whether that shape is a detached copy (else the body itself).
        fn detached(self: &PreparedClips, index: usize) -> bool;
        /// A query prepared (`{"query": "section", ...}`, the only one so
        /// far): `run` gives the answer `query` gives now.
        fn prepare_query(self: &Document, request: &str) -> Result<Box<PreparedQuery>>;
        type PreparedQuery;
        fn run(self: &PreparedQuery) -> Result<String>;
        /// `solve_simulation_study` prepared (its request; mitcad#1335):
        /// the check and the meshing on the document's thread, refused in
        /// words; `run` solves on any thread and answers as the command,
        /// `cancel` stops it soon after, `progress` gives
        /// `{"stage", "fraction"}` while it runs, with `meshing` in the
        /// stage `mesh` (mitcad#6747).
        fn prepare_simulation_solve(self: &Document, request: &str)
        -> Result<Box<SimulationSolve>>;
        type SimulationSolve;
        fn run(self: &SimulationSolve) -> Result<String>;
        fn cancel(self: &SimulationSolve);
        fn progress(self: &SimulationSolve) -> String;
        /// A running topology optimisation's shape so far (mitcad#3281):
        /// `{"iteration", "points", "triangles", "volume", "dropped"}`, or
        /// `{}` before its first iteration.
        fn topology_shape(self: &SimulationSolve) -> String;
        /// A nonlinear solve's increments that have ended, without the
        /// first `from` (mitcad#6789): `[{"step", "from", "to",
        /// "iterations", "converged", "reason", "halved"}]`.
        fn nonlinear_increments(self: &SimulationSolve, from: usize) -> String;
        // Base features from shapes and .f3d bodies (exchange.rs; files
        // are imported and exported with JSON commands).

        /// Adds a base feature holding the shapes as bodies; `json` may give
        /// its name, source, operation, participants and the bodies' names
        /// and colours (reference/README.md). Returns the feature and its bodies.
        fn add_base_feature(self: &mut Document, shapes: &ShapeList, json: &str) -> Result<String>;
        /// Imports the bodies of an .f3d or .f3z file without
        /// history, one base feature per body; returns a JSON report.
        fn import_f3d(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Imports an .f3d design with its timeline replayed as Mitcad
        /// features (T1; options in reference/import-export.md, `import_f3d`); returns the
        /// import report as JSON, or text with `{"text": true}`.
        fn import_f3d_timeline(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Imports a FreeCAD .FCStd document: its stored bodies in its
        /// structure (options in reference/import-export.md, `import_fcstd`); returns the
        /// import report as JSON, or text with `{"text": true}`.
        fn import_fcstd(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Imports the bodies stored in an .ipt part file as base features
        /// (options in reference/import-export.md, `import_ipt`); returns the import
        /// report as JSON, or text with `{"text": true}`.
        fn import_ipt(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Imports an .iam assembly: its occurrences as components and
        /// occurrences, each part with the .ipt import (options in
        /// reference/import-export.md, `import_iam`); returns the import report as JSON,
        /// or text with `{"text": true}`.
        fn import_iam(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Imports an IFC file (.ifc, .ifczip): its spatial structure as
        /// components and its elements' shapes as features and bodies
        /// (options in reference/import-export.md, `import_ifc`); returns the import report
        /// as JSON, or text with `{"text": true}`.
        fn import_ifc(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// The IFC reader's test building (`mitcad_ifc::testdata`), for
        /// `mitcad-cli import-ifc --write-test`.
        fn ifc_test_building() -> String;
        /// Imports an .rvt project's elements, one component per level,
        /// or reads an .rfa family's metadata (options in reference/import-export.md,
        /// `import_rvt`); returns the import report as JSON, or text with
        /// `{"text": true}`.
        fn import_rvt(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Writes the .rvt reader's small test project (or family) file
        /// (tests).
        fn rvt_write_test_file(path: &str, family: bool) -> Result<()>;
        /// Writes the .rvt reader's building test project (walls, a floor, a
        /// grid, a link) to `dir` as building.rvt with its linked.rvt
        /// (mitcad#275).
        fn rvt_write_building_test(dir: &str) -> Result<()>;
        /// Imports a .solidcraft design with its history (mitcad#450; options in
        /// reference/import-export.md, `import_solidcraft`); returns the import report as
        /// JSON, or text with `{"text": true}`.
        fn import_solidcraft(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// "Not a SolidCraft design: …" for a .sc file whose format key is
        /// not SolidCraft's (other programs use .sc too), empty for any
        /// other file (mitcad#1622).
        fn solidcraft_file_check(path: &str) -> String;
        /// Imports a .dwg drawing's 3D content: its solids and meshes as
        /// bodies, its blocks as components with their occurrences
        /// (options in reference/import-export.md, `import_dwg`); returns the import
        /// report as JSON, or text with `{"text": true}`.
        fn import_dwg(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Writes the .dwg reader's test drawing in a version (`R2000`,
        /// `R2018`, ...), with a test case added (`empty-solid`; empty
        /// for none) (tests).
        fn dwg_write_test_file(path: &str, version: &str, test_case: &str) -> Result<()>;
        /// The text form of an `import_dwg` report given as JSON.
        fn dwg_report_text(json: &str) -> String;
        /// Whether an `import_dwg` report given as JSON passes its checks.
        fn dwg_report_passes(json: &str) -> bool;
        /// Imports a .3dm model: its B-reps, extrusions, surfaces and
        /// meshes as bodies by layer, its blocks as components with their
        /// occurrences (options in reference/import-export.md, `import_3dm`); returns the
        /// import report as JSON, or text with `{"text": true}`.
        fn import_3dm(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Writes the .3dm reader's sample model, or a test case of its
        /// writer (`block-in-itself`; tests).
        fn import_3dm_write_test_file(path: &str, test_case: &str) -> Result<()>;
        /// The text form of an `import_3dm` report given as JSON.
        fn import_3dm_report_text(json: &str) -> String;
        /// Whether an `import_3dm` report given as JSON passes its checks.
        fn import_3dm_report_passes(json: &str) -> bool;
        /// Writes the .serp import's test file (mitcad#1870): the reader's
        /// sample scene around B-reps OCCT wrote, or a test case (`newer`:
        /// a format version newer than the reader knows; empty for none).
        fn serp_write_test_file(path: &str, test_case: &str) -> Result<()>;
        /// Imports a .sldprt part's bodies (its active configuration, or
        /// `configuration`) or a .sldasm assembly's components with their
        /// parts' bodies (options in reference/import-export.md, `import_sldprt`,
        /// mitcad#2929); returns the import report as JSON, or text with
        /// `{"text": true}`.
        fn import_sldprt(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Writes the .sldprt/.sldasm reader's test files into a folder
        /// (`Block.SLDPRT`, `Pin.sldprt`, `Imported.sldprt`, `Sub.SLDASM`,
        /// `Top.SLDASM`; tests).
        fn sldprt_write_test_files(dir: &str) -> Result<()>;
        /// The text form of an `import_sldprt` report given as JSON.
        fn sldprt_report_text(json: &str) -> String;
        /// Whether an `import_sldprt` report given as JSON passes its checks.
        fn sldprt_report_passes(json: &str) -> bool;
        /// Imports an XT file, the text form (.x_t) or neutral binary
        /// (.x_b): its bodies, or its assembly's parts as components with
        /// their occurrences (options in reference/import-export.md,
        /// `import_xt`, mitcad#5979); returns the import report as JSON, or
        /// text with `{"text": true}`.
        fn import_xt(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Writes the XT import's test files into a folder (`Cube.x_t`,
        /// `Cube.x_b`, `Cylinder.x_t`, `Cylinder.X_B`, `Frame.x_t`,
        /// `Frame.x_b`, `Foreign.x_t`, `Machine.x_b`; tests).
        fn xt_write_test_files(dir: &str) -> Result<()>;
        /// The text form of an `import_xt` report given as JSON.
        fn xt_report_text(json: &str) -> String;
        /// Whether an `import_xt` report given as JSON passes its checks.
        fn xt_report_passes(json: &str) -> bool;
        /// Imports a .par or .psm component's bodies or an .asm assembly's
        /// components with their files' bodies (options in
        /// reference/import-export.md, `import_par`, mitcad#6766); returns
        /// the import report as JSON, or text with `{"text": true}`.
        fn import_par(self: &mut Document, path: &str, json: &str) -> Result<String>;
        /// Writes the .par/.psm/.asm import's test files into a folder
        /// (`Block.par`, `Folded.psm`, `Changed.par`, `Top.asm` and others,
        /// core/ffi-imports/src/par_import.rs; tests).
        fn par_write_test_files(dir: &str) -> Result<()>;
        /// The text form of an `import_par` report given as JSON.
        fn par_report_text(json: &str) -> String;
        /// Whether an `import_par` report given as JSON passes its checks.
        fn par_report_passes(json: &str) -> bool;
    }

    // Background computation (P7, jobs.rs): the application computes a
    // document on a worker thread and shows the progress of the job.

    /// A snapshot of a job's progress.
    struct JobProgress {
        /// The features before the one being computed (shown as
        /// `position + 1` of `total`); `total` when done.
        position: usize,
        /// The features before the timeline marker.
        total: usize,
        /// Evaluations kept so far in the job (cache hits are not counted).
        evaluated: usize,
        /// The feature being evaluated, or the last one; empty before any.
        feature: String,
        cancelled: bool,
    }

    extern "Rust" {
        /// A job's progress and cancel request; one per job. Both threads
        /// may use it at once.
        type JobControl;

        fn new_job_control() -> Box<JobControl>;
        /// Asks the job to stop before the next feature; what the job ran
        /// then fails with "the computation was canceled" and changes
        /// nothing. A control stays cancelled.
        fn cancel(self: &JobControl);
        fn is_cancelled(self: &JobControl) -> bool;
        /// Why the job was cancelled when not on the user's request (the
        /// memory guard of model commands, mitcad#1480: what its command
        /// failed with); empty otherwise.
        fn cancel_reason(self: &JobControl) -> String;
        fn progress(self: &JobControl) -> JobProgress;
        /// For tests: every evaluation of the job takes `ms` longer.
        fn set_test_delay(self: &JobControl, ms: u32);
        /// For tests: cancelled once `evaluations` evaluations of the job
        /// were kept, as between two features.
        fn set_test_cancel_after(self: &JobControl, evaluations: usize);
        /// The job's question to the user waiting for an answer (one
        /// line), empty when none waits: the .f3d import asks what to do
        /// with the bodies it imported (mitcad#283).
        fn question(self: &JobControl) -> String;
        /// Answers the question waiting ("keep" or "replace").
        fn answer(self: &JobControl, answer: &str);
        /// The document's recomputes report to `control` (and stop when it
        /// is cancelled) until detach_job.
        fn attach_job(self: &mut Document, control: &JobControl);
        fn detach_job(self: &mut Document);
        /// The end of a command's job (mitcad#6624): the Flat Pattern of
        /// each sheet at the marker that has one worked out and kept, so
        /// that the `sheet_bodies` query unfolds nothing; how many were
        /// not kept yet. A cancelled job keeps none.
        fn keep_flat_patterns(self: &Document) -> usize;
        /// How many times a sheet was unfolded for its Flat Pattern so
        /// far; a kept one given again is not counted.
        fn flat_unfolds(self: &Document) -> u64;
    }

    // The result store (P7d, result_store.rs): results of costly
    // evaluations kept on disk, found again by a new document of the
    // same design.

    extern "Rust" {
        /// Recomputes take results from the store in `dir`, stored by the
        /// build `build_id` (geometry::kernel_build_id()), and
        /// persist_results writes there for the document named `label`.
        /// An empty `dir`: no store.
        fn set_result_store(self: &mut Document, dir: &str, build_id: &str, label: &str);
        /// The linked designs the document reads (update_links,
        /// update_link) take results from its store too, and write there
        /// at once what took at least `min_ms` to evaluate (100 unless
        /// set), as persist_results does for the design's own
        /// (mitcad#6131). It stays when the store is changed.
        fn set_linked_min_ms(self: &mut Document, min_ms: f64);
        /// Writes the results of the last recompute that are not stored
        /// yet and whose evaluation took at least `min_ms`; returns JSON
        /// {"results", "shapes", "bytes", "failed", "errors", "ms"}.
        fn persist_results(self: &mut Document, min_ms: f64) -> String;
        /// Writes every result of the last recompute that a store takes
        /// to the store in `dir` (build `build_id`, document `label`),
        /// however quick, leaving the document's own store as it is: the
        /// import process hands its evaluation over to the application
        /// (mitcad#413). The same JSON as persist_results.
        fn hand_off_results(self: &Document, dir: &str, build_id: &str, label: &str) -> String;
        /// hand_off_results and persist_results at once, each result read
        /// and compressed once, on several threads (mitcad#6084): JSON
        /// {"handed", "stored"}, each as persist_results returns it.
        fn hand_off_and_persist(
            self: &Document,
            dir: &str,
            build_id: &str,
            label: &str,
            min_ms: f64,
        ) -> String;
        /// Takes the results persist_results would write (not stored yet,
        /// whose evaluation took at least `min_ms` or were quick and
        /// small) with their shapes' bytes, and marks them written, for
        /// write_taken on another thread (an autosave's, mitcad#1796); the
        /// document may change or go meanwhile. Without a store, none.
        fn take_results_to_write(self: &Document, min_ms: f64) -> Box<ResultWrites>;
        type ResultWrites;
        /// The results taken.
        fn count(self: &ResultWrites) -> usize;
        /// Writes the results taken to the store (once; again, nothing),
        /// on any thread; the same JSON as persist_results.
        fn write_taken(self: &mut ResultWrites) -> String;
        /// When the store holds more than `budget_mb` megabytes, removes
        /// the files used longest ago down to 80 % of it; returns JSON
        /// {"files", "bytes", "removed", "removed_bytes"} (what is left and
        /// what went). Any thread may call it, also while a document uses
        /// the store.
        fn result_store_gc(dir: &str, budget_mb: u64) -> String;
        /// Removes every stored result; the same JSON.
        fn result_store_clear(dir: &str) -> String;
        /// Display meshes kept in the store (mitcad#858). `request`:
        /// {"bodies": ["F2.b0", ...], "options": "<the meshing options>"}.
        /// Gives each body at the marker whose shape has display
        /// triangulations stored for its version and those options its
        /// triangulations back (the shape then counts as meshed for
        /// display); returns JSON {"restored": [uids], "faces", "bytes",
        /// "ms"}. Without a store, nothing.
        fn restore_display_meshes(self: &Document, request: &str) -> String;
        /// Writes the display triangulations of the bodies of `request`
        /// (the same form), each meshed for display to the end, under
        /// their versions and those options; returns JSON {"stored",
        /// "bytes", "failed", "errors", "ms"}.
        fn persist_display_meshes(self: &Document, request: &str) -> String;
        /// Display meshes written after an open (mitcad#880): the store,
        /// the options and the versions of the bodies of `request` (the
        /// same form) as the document has them now, for the application's
        /// writer, which stores the triangulations it took meanwhile on
        /// its own thread; the document may change or go meanwhile.
        fn display_mesh_write(self: &Document, request: &str) -> Box<DisplayMeshWrite>;
        type DisplayMeshWrite;
        /// Whether the body (a uid of the request) can be written: the
        /// document had a store and the body a version.
        fn has_body(self: &DisplayMeshWrite, uid: &str) -> bool;
        /// Writes `mesh`, the body's triangulations as
        /// io::triangulation_bytes gives them, under its version and the
        /// options (whole or not at all); the bytes of the file. Any
        /// thread.
        fn write_body(self: &DisplayMeshWrite, uid: &str, mesh: &[u8]) -> Result<u64>;
        /// Display meshes made during an open's recompute (mitcad#881):
        /// the next recompute through the whole timeline (the open's) puts
        /// each shown body into the feed once no later feature can change
        /// it (mitcad_model::FinalBodies), and closes it when it ends.
        /// `options` are the display meshes' in the store (as in a
        /// request): a body whose version has meshes stored with them is
        /// left to the store.
        fn display_feed(self: &mut Document, options: &str) -> Box<DisplayFeed>;
        type DisplayFeed;
        /// The bodies put in since the last take, waiting up to `wait_ms`
        /// for the first: their uids, and their shapes pushed to `shapes`
        /// in the same order (shared with the document's body states, to
        /// be read only); none once the recompute ended and all were
        /// taken (`is_done`). Any thread.
        fn take(self: &DisplayFeed, wait_ms: u32, shapes: Pin<&mut ShapeList>) -> Vec<String>;
        /// The recompute ended and every body was taken.
        fn is_done(self: &DisplayFeed) -> bool;
        /// Bodies put in, those of them left to the store's meshes, and
        /// those a later feature changed all the same (0 unless the
        /// classification missed one).
        fn given(self: &DisplayFeed) -> usize;
        fn left_to_store(self: &DisplayFeed) -> usize;
        fn changed_later(self: &DisplayFeed) -> usize;
        /// The most memory the document's cached results may take,
        /// estimated; beyond it the results used longest ago go (they can
        /// still come from the store). 0: no limit.
        fn set_memory_cache_budget(self: &mut Document, megabytes: u64);
    }

    // Projects and designs in them, design files of version 3 (P12a): in a
    // folder with .mitcad/project.json, base features' B-rep data is kept in
    // the project's store (.mitcad/brep) and the design file refers to it.

    /// What a copy of a design as another file did (mitcad#6254,
    /// mitcad#6383).
    struct CopiedDesignFiles {
        /// How many linked components the copy does not follow, their
        /// files being outside its project: they keep the bodies saved.
        links_not_followed: usize,
        /// The copies of linked designs written with it (their whole
        /// paths), in the project's `parts` folder.
        brought: Vec<String>,
    }

    extern "Rust" {
        /// Reads the design file at `path`, a version 3 file's B-rep data
        /// from the store of the project it is in. Nothing is computed.
        fn load_design(path: &str) -> Result<Box<Document>>;
        /// The same with the file's text read by the caller.
        fn load_document_at(json: &str, path: &str) -> Result<Box<Document>>;
        /// Writes the design file to `path`, whole or not at all, in
        /// `format`: "auto" (version 3 in a project, else a single-file
        /// design), "single" (version 2, B-rep data inside) or "project"
        /// (version 3; the path must be in a project). Returns the text
        /// written.
        fn save_design(self: &Document, path: &str, format: &str) -> Result<String>;
        /// `save_design` as the application's Save does it (mitcad#1088):
        /// the design's statistics stamped (now, the operating system's
        /// user, this MitCad) when the file changes, and with them
        /// `preview`, a PNG of the 3D view, as the preview the file carries
        /// for file managers (mitcad#1539); empty: the design keeps the
        /// one it has.
        fn save_design_stamped(
            self: &Document,
            path: &str,
            format: &str,
            preview: &[u8],
        ) -> Result<String>;
        /// Save As for an already named design, keeping relative links at
        /// their original targets if its folder changes.
        fn save_design_as_stamped(
            self: &mut Document,
            previous: &str,
            path: &str,
            format: &str,
            preview: &[u8],
        ) -> Result<String>;
        /// How long the design has been open and worked on since it was
        /// opened or made (mitcad#6378), in seconds: the next stamped save
        /// that changes the file adds to its totals what they do not hold
        /// yet. No change of the design.
        fn set_session_time(self: &Document, open_seconds: u64, active_seconds: u64);
        /// This document is the design of `before` read from its file
        /// again (Revert): the session goes on, and what `before` added
        /// to the totals is not added once more (mitcad#6378).
        fn continue_session(self: &Document, before: &Document);
        /// Writes a copy of the design read from `previous` to `path`
        /// (mitcad#6254, Version History's Save Copy As): `format` as in
        /// save_design, nothing computed or stamped, relative links kept
        /// at their original targets if the folder changes. With
        /// `bring_linked` the linked designs outside the copy's project
        /// are copied into its `parts` folder and the copies linked
        /// (mitcad#6383).
        fn save_design_copy(
            self: &mut Document,
            previous: &str,
            path: &str,
            format: &str,
            bring_linked: bool,
        ) -> Result<CopiedDesignFiles>;
        /// The same of the design file `source` as it is saved (the
        /// Projects panel's Duplicate Design), in the "auto" format; an
        /// error when the copy would lack something the file holds.
        fn duplicate_design(
            source: &str,
            path: &str,
            bring_linked: bool,
        ) -> Result<CopiedDesignFiles>;
        /// The designs `bring_linked` would copy for a copy of the design
        /// read from `previous` at `path`: linked, also through another
        /// design, and outside its project. Writes nothing.
        fn designs_to_bring(self: &Document, previous: &str, path: &str) -> Result<Vec<String>>;
        /// The same of the design file `source`.
        fn designs_to_bring_from(source: &str, path: &str) -> Result<Vec<String>>;
        /// The designs of its project that use the design file `path`
        /// (mitcad#6695): linked as a component, or shown in a drawing.
        fn designs_linking(path: &str) -> Result<Vec<String>>;
        /// What opening the file changed or could not find (missing B-rep
        /// data, renamed parameters).
        fn load_warnings(self: &Document) -> Vec<String>;
        /// Makes folder `dir` a project: the marker and the recommended
        /// .gitattributes and .gitignore lines. Returns JSON {"root",
        /// "written": [files]}.
        fn init_project(dir: &str) -> Result<String>;
        /// The folder of the project a file (which need not exist) is in:
        /// the nearest one upwards with the marker; "" when there is none.
        fn find_project(path: &str) -> String;
    }

    // Version history (P12b, core/vcs): a project whose folder is the root
    // of a git repository records its versions as commits.

    extern "Rust" {
        type Project;
        /// The project with version history that a file (which need not
        /// exist) or a project's folder is in; the error says why there is
        /// none.
        fn open_project(path: &str) -> Result<Box<Project>>;
        /// Makes folder `dir` a project with version history: the marker,
        /// .gitattributes, .gitignore, a git repository and a first version
        /// by `author` ("Name <email>", or "" for git's configured author).
        /// Returns JSON {"root", "branch", "commit", "written", ...}.
        fn init_project_history(dir: &str, author: &str) -> Result<String>;
        /// Runs a version history command (JSON, reference/documents.md "Version
        /// history": commit, history, read_version, restore, changes,
        /// status, identity, resolve, info; "Comparison of versions":
        /// diff); returns its result.
        fn command(self: &Project, json: &str) -> Result<String>;
        /// The same, answered in text for people (mitcad-cli).
        fn command_text(self: &Project, json: &str) -> Result<String>;
        /// Reads the design file at `path` as it was in version `rev`, its
        /// B-rep data from that version. Nothing is computed, and linked
        /// components keep the bodies saved with the version.
        fn load_version(project: &Project, rev: &str, path: &str) -> Result<Box<Document>>;
        /// Saving versions in the application (P12d): folder `dir` made a
        /// project with a git repository but no version yet, so that the
        /// author can be shown before init_project_history records the
        /// first one.
        fn create_project_repository(dir: &str) -> Result<Box<Project>>;
        /// The work tree of the git repository a folder (which need not
        /// exist) is in, or "" when it is in none.
        fn git_repository_root(path: &str) -> String;
    }

    // Comparison of versions (P12c, diff.rs): what differs between two
    // designs in the model's terms (reference/documents.md "Comparison of versions").

    extern "Rust" {
        /// What differs from document `from` to document `to` (their
        /// definitions; nothing is computed) as JSON; options (JSON, or
        /// ""): `text` (text for people instead), `geometry` (also the
        /// bodies' volumes and areas as last computed), `from` and `to`
        /// (names of the two for the answer).
        fn diff_documents(from: &Document, to: &Document, json: &str) -> Result<String>;
    }

    // Remote repositories (P12 remote, remote.rs): the version history
    // shared through a git server or a folder, with the system's git
    // program for the network (reference/documents.md "Remote repositories").

    /// A snapshot of a remote operation's progress.
    struct SyncProgress {
        /// git's phase (`Receiving objects`); empty before git reports one.
        text: String,
        /// Its percentage, or -1 when git gives none.
        percent: i32,
        cancelled: bool,
    }

    extern "Rust" {
        /// The progress and cancel request of a remote operation; one per
        /// operation. Both threads may use it at once.
        type SyncControl;

        fn new_sync_control() -> Box<SyncControl>;
        /// Ends the git program the operation runs; the operation then
        /// answers with the error class "cancelled". A control stays
        /// cancelled.
        fn cancel(self: &SyncControl);
        fn is_cancelled(self: &SyncControl) -> bool;
        fn progress(self: &SyncControl) -> SyncProgress;
        /// Runs a version history command as command() does; a remote
        /// command (git_info, remote_info, remote_check, remote_set,
        /// remote_remove, connect, fetch, push, sync_plan, sync) reports
        /// its progress to `control` and stops when it is cancelled.
        fn command_with(self: &Project, json: &str, control: &SyncControl) -> Result<String>;
        /// Opens a project from the remote at `url` into folder `dir` (new,
        /// or empty) with git clone. JSON {"root", "url", "branch", "head",
        /// "files", "error", "log"}: a failure (no git, sign-in, network,
        /// not a project, cancelled) is in "error" and leaves no folder; in
        /// text (`text`) it is an error.
        fn clone_project(url: &str, dir: &str, control: &SyncControl, text: bool)
        -> Result<String>;
        /// The git program, its version and git-lfs's: JSON {"path",
        /// "version", "lfs", "supported", "minimum", "error"}, or text.
        fn git_info(text: bool) -> String;
        /// The git program remote work uses from now on: Preferences'
        /// choice (a path, or "" for none: `MITCAD_GIT`, else `PATH`). Held
        /// under a lock, never written to the process environment, so it
        /// may change while git runs on other threads (mitcad#6034); a run
        /// going on keeps the program it was started with.
        fn set_git_program(program: &str);
        /// The JSON answer of remote command `command` (from command()) as
        /// text for people, a failure too: what a sync did before it
        /// stopped and why, with its conflicts and their versions.
        fn describe_remote(command: &str, answer: &str) -> Result<String>;
        /// The git program at `program` (a path, or "" for the one remote
        /// work finds), as git_info in JSON: what Preferences shows of a
        /// program before it is chosen. `environment` (a JSON object of
        /// the variables) and `temp_dir` are the process's, taken on the
        /// UI thread: the check runs on another and reads none of the
        /// process's environment (mitcad#5518).
        fn git_info_at(program: &str, environment: &str, temp_dir: &str) -> String;
    }

    // Component libraries (mitcad#64, mitcad#63, libraries.rs): libraries
    // in git repositories, fetched into a cache;
    // documents read library parts from it (reference/linked-designs.md "Component
    // libraries").

    extern "Rust" {
        /// The cache directory shared by the application and CLI, including
        /// MITCAD_LIBRARIES_DIR when set.
        fn default_libraries_directory() -> String;
        /// Sets where fetched libraries are kept (JSON {"root", "extra"};
        /// "" for the default: MITCAD_LIBRARIES_DIR, else the user's data
        /// folder) and lets documents read library parts from there.
        /// Returns {"root", "extra"}.
        fn configure_libraries(json: &str) -> Result<String>;
        /// Runs a library command (library_fetch, library_list,
        /// library_show, library_search, library_preview, library_diff,
        /// library_check, library_index, library_init, library_add,
        /// licenses); a fetch reports its progress to `control`.
        fn library_command(json: &str, control: &SyncControl) -> Result<String>;
        /// A library command's JSON answer as text for people.
        fn describe_library(command: &str, answer: &str) -> Result<String>;
        /// The parts_list query's answer as text (mitcad-cli parts).
        fn describe_parts(answer: &str) -> Result<String>;
    }

    // Import threads the hang watchdog gave up (mitcad#82, f3d_import.rs).

    extern "Rust" {
        /// How many import threads the hang watchdog gave up still run
        /// (their geometry kernel call has not returned), with the
        /// workers that evaluated definitions ahead and still run
        /// (mitcad#95). A process that
        /// ends while one runs ends with std::_Exit once its output is
        /// written, without its static destructors, which would tear down
        /// OCCT's state under the thread.
        fn abandoned_imports() -> usize;
    }

    // Local and Cloud projects (mitcad#89, projects.rs): what a folder is,
    // what a remote holds, projects made and opened from a remote, shared
    // folders and SSH host keys (reference/documents.md "Projects"). A project's own
    // commands (project_settings, set_project_settings, set_identity,
    // remember_design) are Project commands.

    extern "Rust" {
        /// Runs a command without a project (inspect_folder, check_remote,
        /// create_project, clone_project, init_bare, host_keys,
        /// trust_host_key, ssh_public_key, git_info); one that uses git or
        /// the network reports its progress to `control` and stops when it
        /// is cancelled. JSON with "error" (null on success) and "log".
        fn projects_command(json: &str, control: &SyncControl) -> Result<String>;
        /// The same answered in text for people (mitcad-cli); a failure in
        /// the answer's "error" is an error.
        fn projects_command_text(json: &str, control: &SyncControl) -> Result<String>;
    }

    // Live updates (mitcad#89, live.rs): the MQTT client of Cloud
    // projects, all in Rust (core/vcs/src/remote/mqtt); the application
    // gets checked events as JSON (reference/documents.md "Live updates").

    extern "Rust" {
        /// The application's live updates: one connection per broker, user
        /// and prefix, shared by the projects on it. Both threads may use
        /// it at once: the commands on the UI thread, the events on a
        /// worker thread.
        type LiveHub;

        fn new_live_hub() -> Box<LiveHub>;
        /// Runs a live command (connect, subscribe, unsubscribe, watch,
        /// publish, disconnect, status, test, close); returns its JSON
        /// answer. `test` blocks up to its timeout: run it on a worker
        /// thread.
        fn command(self: &LiveHub, json: &str) -> Result<String>;
        /// The checked events that waited, after waiting up to
        /// `timeout_ms` for one: JSON {"events": [...], "lost", "closed"};
        /// at once when the hub is closed.
        fn events(self: &LiveHub, timeout_ms: u32) -> String;
    }

    // The AI chat panel (mitcad#947, chat.rs; core/mcp/src/chat.rs): the
    // agents' command lines and messages, approvals, the undo merge and the
    // history format as JSON requests, and the agents' output as panel
    // events.

    extern "Rust" {
        /// One request ({"op": ...}); JSON with "error" when it fails.
        fn agent_chat(request: &str) -> String;
        type ChatStream;
        /// The output stream of an agent ("claude", "codex", "acp": a custom
        /// command over the Agent Client Protocol; the API agents
        /// "anthropic", "ollama", "lmstudio", "openai").
        fn new_chat_stream(agent: &str) -> Result<Box<ChatStream>>;
        /// The panel events of one output line, a JSON array.
        fn feed_line(self: &mut ChatStream, line: &str) -> String;
        /// A control of the stream (Codex: start, message, interrupt): its
        /// panel events, a JSON array, or an object with "error".
        fn control(self: &mut ChatStream, request: &str) -> String;
    }

    // The rolled-back features evaluated in the background (mitcad#1267,
    // background.rs; app/framework/DocumentSession.cpp): a fork of the
    // document with its marker at the end, run on a thread of its own
    // while the window is idle, and adopted by the document.

    extern "Rust" {
        type BackgroundRun;
        /// A run of the features after the marker on a fork of the
        /// document, reporting to `control` (cancelled through it); empty
        /// (is_empty) when there is nothing after the marker to evaluate.
        /// Made on the thread that owns the idle document.
        fn background_run(self: &Document, control: &JobControl) -> Box<BackgroundRun>;
        /// Takes what the run evaluated (also before a cancel) into the
        /// document's cache, when the document's definition is still the
        /// one the run was made from, the nearest the marker first and
        /// within the memory budget; returns how many results were taken.
        /// The run must have ended.
        fn adopt_background_run(self: &mut Document, run: Box<BackgroundRun>) -> usize;
        fn is_empty(self: &BackgroundRun) -> bool;
        /// The features after the marker it evaluates.
        fn rolled_back(self: &BackgroundRun) -> usize;
        /// Runs it to the end of the timeline on the calling thread (the
        /// background one); false when cancelled. Failed features are not
        /// reported.
        fn run(self: &mut BackgroundRun) -> bool;
        /// The features it evaluated, also those of a cancelled run.
        fn evaluated(self: &BackgroundRun) -> usize;
        /// The revision of the document's state it was made from.
        fn base_revision(self: &BackgroundRun) -> u64;
    }

    // Export on Save (mitcad#7241, export_on_save.rs;
    // app/files/ExportOnSaveWriter.cpp): a save's STEP, STL and 3MF files,
    // written from a copy of the saved document on another thread.

    extern "Rust" {
        type ExportRun;
        /// Whether a save writes other files besides the design.
        fn exports_on_save(self: &Document) -> bool;
        /// The files of the save just made, for another thread; `request`
        /// is `write_export_on_save`'s, without `cmd`. Made on the thread
        /// that owns the idle document.
        fn export_on_save_run(
            self: &Document,
            request: &str,
            control: &JobControl,
        ) -> Result<Box<ExportRun>>;
        /// Whether every file is as it was: nothing to write.
        fn is_settled(self: &ExportRun) -> bool;
        /// Writes the files not written yet on the calling thread (the
        /// worker's), and tells what became of each, as
        /// `write_export_on_save` answers.
        fn run(self: &mut ExportRun) -> String;
        /// The files another save wrote since the run was made, as the
        /// request's `written`: known as this design's then.
        fn know(self: &mut ExportRun, written: &str) -> Result<()>;
        /// The user lets the files that MitCad did not write be replaced:
        /// the next run writes those alone.
        fn replace(self: &mut ExportRun);
    }

    // model_render's ray-traced picture on the headless MCP server
    // (mitcad#1489, mcp/raytrace.rs): mitcad-cli renders it through the
    // Cycles render worker (tools/cli/mcp-raytrace.cpp).

    unsafe extern "C++" {
        include!("bridge/mcp_raytrace.hpp");
        type McpRaytracer;
        /// The picture for a JSON request; JSON: the image or an error.
        fn render(self: &McpRaytracer, document: &Document, request: &str) -> String;
    }

    extern "Rust" {
        /// run_mcp, with model_render's quality "raytrace" rendered by
        /// `raytracer` (none: refused, as run_mcp does).
        fn run_mcp_raytraced(
            workspace: &str,
            read_only: bool,
            memory_limit_mib: f64,
            raytracer: UniquePtr<McpRaytracer>,
        ) -> Result<()>;
    }

    // The component browser's zip downloads (mitcad#1579,
    // web_downloads.rs; app/webbrowser/ComponentBrowser.cpp).

    extern "Rust" {
        /// The files of a zip (not its folders) as JSON `[{"name",
        /// "size"}]`, names with `/` between folders; names that would
        /// leave their folder are left out. An error for a file that is
        /// not a zip.
        fn zip_list(zip: &str) -> Result<String>;
        /// Writes the zip's file `name` (as zip_list names it) to the file
        /// `target`, its folders made; refused for an encrypted entry or
        /// one over the reader's limits.
        fn zip_extract(zip: &str, name: &str, target: &str) -> Result<()>;
        /// Unpacks selected web models (a JSON array of names) with their
        /// glTF sidecars, into a new directory under the download folder.
        fn zip_web_extract(zip: &str, chosen: &str, root: &str) -> Result<()>;
        /// Keeps a waiting glTF web model's sidecars beside its copy.
        fn copy_web_gltf_resources(source: &str, target: &str) -> Result<()>;
        /// A zip read once and kept in memory while its files are listed
        /// and written (mitcad#6299).
        type OpenZip;
        /// Opens a zip; an error for a file that is not one.
        fn zip_open(zip: &str) -> Result<Box<OpenZip>>;
        /// As zip_list, of the open zip.
        fn list(self: &OpenZip) -> String;
        /// As zip_extract, of the open zip.
        fn extract(self: &OpenZip, name: &str, target: &str) -> Result<()>;
        /// For tests: how many zips the functions of this block opened
        /// since the process started.
        fn zip_opens() -> u64;
    }

    // Kernel calls given up by a Cancel or the time limit (mitcad#1917,
    // kernel/abandon.rs).

    extern "Rust" {
        /// The kernel's time limit in seconds (0: none): a kernel call of
        /// those that may not return (fillets, chamfers, shells and
        /// offsets, sweeps, lofts, healing: kernel/abandon.rs,
        /// mitcad#1922; tapered extrusions and booleans are given up on a
        /// cancel only, mitcad#4673, mitcad#6181)
        /// that runs longer is given up and the feature fails "the
        /// geometry kernel did not finish within N s".
        /// From MITCAD_KERNEL_TIME_LIMIT, 300 s by default.
        fn kernel_time_limit() -> f64;
        /// Sets it for the whole process (0: none).
        fn set_kernel_time_limit(seconds: f64);
        /// For tests: every such call first waits `seconds` (0: none),
        /// deaf to every cancel and limit, as a call that does not return
        /// (MITCAD_TEST_KERNEL_HANG).
        fn set_test_kernel_hang(seconds: f64);
        /// The same for the booleans alone (MITCAD_TEST_BOOLEAN_HANG,
        /// mitcad#6181), which set_test_kernel_hang leaves as they are.
        fn set_test_boolean_hang(seconds: f64);
    }

    // MitCad Cloud projects (mitcad#1957, cloud.rs): sign-in, browsing,
    // working copies, uploads, edit locks, rights and live events
    // (reference/documents.md "MitCad Cloud").

    extern "Rust" {
        /// Runs a MitCad Cloud command; one that uses the network reports
        /// its progress to `control` and stops when it is cancelled.
        /// JSON with "error" (null on success) and "session" (a rotated
        /// refresh token for the keychain, or null).
        fn cloud_command(json: &str, control: &SyncControl) -> String;
        /// The app's release version for every request to the service
        /// (`X-MitCad-App`, the User-Agent; mitcad#2354): once, at
        /// start-up, before the first request; false when already fixed.
        fn cloud_set_app_version(version: &str) -> bool;
        /// For the UI tests only: serves the in-process stand-in for the
        /// service (core/cloud's `fake`, its seeded accounts and projects;
        /// `scenario` "journeys" or "troubles" adds the other account's and
        /// the service's reactions of the shared UI scripts, "feedback" a
        /// known public issue and the team's reply to each new report,
        /// "instructions" projects with instructions for AI assistants,
        /// "sync" the settings profiles, "" none; the others in cloud.rs) on
        /// 127.0.0.1 at `port` (0: a free one), writes its address to
        /// `address_file` and serves until the process ends.
        fn cloud_test_server(port: u16, address_file: &str, scenario: &str) -> Result<()>;
    }

    // Edit in Place (mitcad#2321, edit_in_place.rs;
    // app/files/MainWindowEditInPlace.cpp): a linked component's design
    // edited inside the assembly that holds it. The JSON of each is
    // reference/linked-designs.md's "Edit in Place".

    extern "Rust" {
        /// Which design's file `component` of `holder` is edited in, or
        /// opened from with `open` (mitcad#7205): through the linked
        /// designs, whose files are read; `request`: `component`, `base`
        /// (the holder's folder), `open`. JSON answer.
        fn in_place_target(holder: &Document, request: &str) -> Result<String>;
        /// `linked` (the design of the holder's linked component) shows the
        /// assembly around it without an undo step;
        /// `request`: `component`, `holder` (its name). JSON answer.
        fn begin_edit_in_place(
            linked: &mut Document,
            holder: &Document,
            request: &str,
        ) -> Result<String>;
        /// Ends it: the assembly goes from `linked`, and the holder takes
        /// its saved bodies as one undo step; `request`: `component`,
        /// `base` (the holder's folder), `discard`, `keep_pending`. JSON answer.
        fn finish_edit_in_place(
            holder: &mut Document,
            linked: &mut Document,
            request: &str,
        ) -> Result<String>;
    }

    // The tutorials' bridge (mitcad#2371, tutorial_bridge.rs;
    // app/tutorials/MainWindowTutorials.cpp): what a tutorial's page reads
    // of the design of its window, docs/tutorials.md "Reading the design".

    extern "Rust" {
        /// The answer to a page's `query` (JSON), or the refusal in words;
        /// `open_sketch`: the sketch open in the window (a uid, empty for
        /// none); `design`: the window's design name.
        fn tutorial_query(
            document: &Document,
            request: &str,
            open_sketch: &str,
            design: &str,
        ) -> Result<String>;
    }

    // Circuit boards' 3D model folders (mitcad#3110; app/files/
    // BoardModelFolders.cpp): Preferences' folders for the variables of
    // boards' model paths, which Insert Board, Update Link, opening a
    // design and the links' check read (reference/manufacturing.md "Circuit boards: 3D
    // model folders for variables").

    extern "Rust" {
        /// Sets MitCad's folders for the variables of boards' 3D model
        /// paths for the whole process: a JSON object of a variable's name
        /// and its folder each (`{"KICAD9_3DMODEL_DIR": "/opt/kicad/3d"}`;
        /// "" or `{}`: none). At start and when the preference changes.
        fn set_board_model_folders(json: &str) -> Result<()>;
    }

    // The conversation saved with a design (mitcad#3289, conversation.rs;
    // app/agent/MainWindowChat.cpp): Save Conversation to Model sets a
    // single-file design's own, which its saves keep, or writes a design in
    // a project into a single-file copy outside the project with it.

    extern "Rust" {
        /// The conversation the design's single file saves with it, as
        /// JSON; empty: none.
        fn design_conversation(self: &Document) -> String;
        /// Sets it (the chat logic's `history_snapshot`); "": none. A
        /// snapshot of the wrong form is an error.
        fn set_design_conversation(self: &Document, json: &str) -> Result<()>;
        /// Writes a single-file copy of the design with the conversation
        /// `json` to `path` (outside projects; relative links rebased from
        /// `previous`, the design's own file); the document stays as it
        /// is. Returns the text written.
        fn save_design_copy_with_conversation(
            self: &Document,
            previous: &str,
            path: &str,
            json: &str,
        ) -> Result<String>;
    }

    // Point data files of unsaved full imports (mitcad#3434; app/
    // MainWindowPointClouds.cpp): the files of the point data folder that
    // no design needs any more, removed (reference/import-export.md "Point data files no
    // design needs").

    extern "Rust" {
        /// Sweeps the point data folder (`point_cloud_store::sweep`):
        /// `recovery_dir` is the autosave's recovery folder (empty: none),
        /// whose designs keep the files they name. The answer: `{"removed":
        /// [names], "bytes", "in_use", "recoverable", "recent"}`.
        fn sweep_point_data(recovery_dir: &str) -> String;
    }

    // What the projects' reads find, kept for the next runs (mitcad#6128;
    // app/projects/ProjectsTree.cpp).

    extern "Rust" {
        /// Keeps what `project_tree` found of each project and still holds
        /// (its history while HEAD stays, the digests of untouched files)
        /// in the folder `folder` (empty: for this process only), for runs
        /// of the application's version `version`.
        fn keep_project_reads_in(folder: &str, version: &str);
    }

    // Export Drawing Pack (mitcad#3493, pack.rs; app/files/DrawingPack.cpp,
    // tools/cli/pack.cpp): the deliverables of several designs of a project
    // written into one folder in one run, on designs read without a window
    // (reference/import-export.md "Export Drawing Pack").

    extern "Rust" {
        /// What the computed design offers a pack (`{"name"}`: its file's
        /// name): its rows (the design, its components, its bodies) with
        /// their export items and the stems of their files. JSON answer.
        fn pack_items(self: &Document, request: &str) -> Result<String>;
        /// Writes the design's pack items (`items` with their paths, and
        /// the pack's options), each by its single export's command; one
        /// that fails is that item's `error`. Nothing is added to the
        /// design. JSON answer.
        fn export_pack_items(self: &mut Document, request: &str) -> Result<String>;
        /// The pack's file names (prefix, stamp, the items' stems) and the
        /// names that are taken, with the choices made for them. JSON
        /// answer.
        fn pack_file_names(request: &str) -> Result<String>;
    }

    // A project's design file that held a saved conversation (mitcad#3472,
    // conversation.rs; app/MainWindow.cpp's save): a save keeps it in a
    // single-file copy outside the project before writing the file
    // without it.

    extern "Rust" {
        /// Where the last save kept the conversation the project's file
        /// held, once; empty: none since it was asked.
        fn take_conversation_copy(self: &Document) -> String;
        /// Where the last save of a trial version kept the design as it was
        /// before the trial, once (mitcad#5973); empty: none.
        fn take_before_trial_copy(self: &Document) -> String;
    }

    // The command line tool's saves (mitcad#5009, drawn_preview.rs;
    // tools/cli/import.cpp's save_document and main.cpp's convert): a
    // design without a preview gets one drawn by the model's software
    // renderer, so that file managers show a thumbnail.

    /// What `save_design_drawing_preview` wrote.
    struct PreviewedSave {
        /// The text written, as `save_design` returns it.
        text: String,
        /// Why the design was saved without a preview (no body to draw, a
        /// picture that failed); empty when it has one.
        warning: String,
    }

    extern "Rust" {
        /// `save_design` for a program without a 3D view: a design that
        /// has a preview keeps it, one without is computed and gets the
        /// bodies it shows drawn from the isometric view (256 x 192 pixels)
        /// as its preview before it is written.
        fn save_design_drawing_preview(
            self: &mut Document,
            path: &str,
            format: &str,
        ) -> Result<PreviewedSave>;
    }

    // A profile's face built off the document (mitcad#5257): the view's
    // refresh prepares the regions whose faces it has not kept while the
    // document is idle, and builds them on all cores, each from its own
    // copy of the numbers.
    extern "Rust" {
        /// What `profile_shape` builds its face from (the sketch's frame
        /// and the region's pieces), copied; empty when there is no such
        /// region.
        fn prepare_profile(self: &Document, sketch: &str, region: &str) -> Box<PreparedProfile>;
        type PreparedProfile;
        /// The face `profile_shape` gives for the same region, or null; it
        /// reads only the prepared copy, so several may be built at once
        /// on other threads.
        fn build(self: &PreparedProfile) -> SharedPtr<Shape>;
    }

    // The check before mitcad-cli replaces a design file (mitcad#5703,
    // write_guard.rs): the owner file of a design open in a running MitCad
    // (the command line's guard) and a project's edit locks.
    unsafe extern "C++" {
        include!("bridge/design_write_guard.hpp");
        type DesignWriteGuard;
        /// Empty when the design file may be replaced; else why not.
        /// `project_refusal`: why the design's edit lock in its project
        /// refuses the write, empty when it does not.
        fn check(self: &DesignWriteGuard, path: &str, project_refusal: &str) -> String;
    }

    extern "Rust" {
        /// Every design file this process writes from now on is checked
        /// right before it is replaced by `guard`, which is told whether
        /// a design in a project is refused by its edit lock on the
        /// project's remote (none: only the edit locks are respected). A
        /// refusal is the write's error.
        fn guard_design_writes(guard: UniquePtr<DesignWriteGuard>);
    }

    // AI assistant content (mitcad#5776, agent_content.rs;
    // app/agent/AgentContent.cpp): the user's local approvals of the
    // project's and the design's instructions and of the comments, and
    // what MCP and the chat may disclose of each open document. JSON as
    // `mitcad_mcp::agent_content` writes it.

    extern "Rust" {
        type AgentApprovals;
        /// The store in `path` (empty: the user's default place); a store
        /// that cannot be read approves nothing until it is saved again.
        fn new_agent_approvals(path: &str) -> Box<AgentApprovals>;
        /// The store's file; empty when no place is known.
        fn path(self: &AgentApprovals) -> String;
        /// Why the store could not be read or written last; empty when it
        /// could.
        fn problem(self: &AgentApprovals) -> String;
        /// Reads the file again (another MitCad may have written it).
        fn reload(self: &mut AgentApprovals);
        /// A document's disclosure: what `set_mcp_disclosure` takes in its
        /// `documents`.
        fn disclosure(
            self: &AgentApprovals,
            document: &str,
            design_source: &str,
            project_source: &str,
            project_instructions: &str,
            design_instructions: &str,
        ) -> String;
        /// Approves an item of a source with this content (the review, a
        /// person's choice only); saved at once. Whether it changed.
        fn approve(
            self: &mut AgentApprovals,
            source: &str,
            item: &str,
            digest: &str,
            text: &str,
        ) -> Result<bool>;
        /// Revokes an item's approval, or every item of the source when
        /// `item` is empty; saved at once. How many were revoked.
        fn revoke(self: &mut AgentApprovals, source: &str, item: &str) -> Result<usize>;
        /// Disables (Open Without AI Instructions) or enables an
        /// instruction scope (`project`, `design`) for a document.
        fn set_disabled(
            self: &mut AgentApprovals,
            design_source: &str,
            scope: &str,
            disabled: bool,
        ) -> Result<bool>;
        /// Disables both instruction scopes for each of these designs
        /// (Open Without AI Instructions), saved once.
        fn disable_instructions(
            self: &mut AgentApprovals,
            design_sources: Vec<String>,
        ) -> Result<bool>;
        /// A design without a file saved to one keeps the approvals made
        /// while it was written.
        fn rename_source(self: &mut AgentApprovals, from: &str, to: &str) -> Result<bool>;
        /// Every piece of a document's content for the review, with its
        /// status (JSON array); `comments` the `comments` answer or empty,
        /// `notebook` the `notebook_pieces` answer or empty.
        fn review_items(
            self: &AgentApprovals,
            disclosure: &str,
            comments: &str,
            notebook: &str,
        ) -> String;
        /// The pieces waiting for review by kind (JSON object with total).
        fn agent_pending_counts(disclosure: &str, comments: &str, notebook: &str) -> String;
        /// Of the review after a save of the user's what they wrote
        /// themselves, given the review before it (both `review_items`'
        /// answers; JSON array).
        fn agent_own_items(before: &str, after: &str) -> String;
        /// What of the review waits on a page (`notebook`: the
        /// `notebook_pieces` answer) and on these to-dos (JSON array of ids).
        fn agent_waiting_on(items: &str, notebook: &str, page: &str, todos: &str) -> String;
        /// Whether everything of a `notebook_pieces` answer is approved, and
        /// why an assistant's export of a drawing that shows it is refused
        /// while it is not.
        fn agent_all_approved(notebook: &str, disclosure: &str) -> bool;
        fn agent_drawing_withheld() -> String;
        /// A `comments` answer with what is not approved withheld: what the
        /// chat attaches to a message, checked when it is sent.
        fn agent_filter_comments(comments: &str, disclosure: &str) -> String;
        /// The `agent_instructions` answer of a disclosure.
        fn agent_instructions_answer(disclosure: &str) -> String;
        /// The source of a design (`path` empty: one without a file, by
        /// `unsaved_key`) and of a project's folder.
        fn agent_design_source(path: &str, unsaved_key: &str) -> String;
        fn agent_project_source(root: &str) -> String;
        /// The digest of instructions' text.
        fn agent_instructions_digest(text: &str) -> String;
        /// `mitcad-cli ai-content` (mitcad#6100) with the arguments after
        /// it, at the process's own terminal: the exit status. Its usage.
        fn agent_content_command(arguments: Vec<String>) -> i32;
        fn agent_content_usage() -> String;
        /// What may be disclosed of the open documents (`{"current",
        /// "documents"}`): the notifications to send, one per line, or
        /// empty.
        fn set_mcp_disclosure(self: &mut LiveMcpSession, state: &str) -> Result<String>;
    }

    // The state a recovery copy is written from (mitcad#5863,
    // recovery_state.rs; app/files/RecoveryFiles.cpp): taken after each
    // finished change, so that a window that does not answer still leaves
    // a copy of its design.

    extern "Rust" {
        /// A document's definition state at one moment, apart from the
        /// document: any thread may read it while the document changes.
        type RecoveryState;
        /// The idle document's state now, with the timeline marker at
        /// `marker` (what an open edit restores), or where it is for a
        /// marker below zero. Nothing is serialized yet.
        fn recovery_state(self: &Document, marker: i64) -> Box<RecoveryState>;
        /// The design file, as the document's to_json gave it then.
        fn design_json(self: &RecoveryState) -> String;
    }

    // Test flights of a study's aircraft (mitcad#6077, flight.rs).

    /// The aircraft of a test flight at a moment: metres, seconds, radians.
    struct FlightFrame {
        time: f64,
        /// The centre of gravity from the start's place on the ground:
        /// along the start heading, to its right, down (the height is
        /// minus the last).
        position: [f64; 3],
        /// The unit quaternion w, x, y, z that turns the aircraft's axes
        /// (forward, right, down) into the ground's.
        attitude: [f64; 4],
        /// Through the air.
        speed: f64,
        height: f64,
        climb_rate: f64,
        angle_of_attack: f64,
        /// The share of the wing and tail area that is stalled.
        stalled: f64,
        throttle: f64,
        /// Whether the flight has ended.
        over: bool,
        /// The speed at which it touched the ground, -1 when it did not.
        ground_speed: f64,
    }

    extern "Rust" {
        /// The flight of an aerodynamics study's aircraft from the
        /// study's flight settings; refused in words. The design is not
        /// changed and the document stays free while it runs.
        fn prepare_flight(self: &Document, study: &str) -> Result<Box<ViewFlight>>;
        type ViewFlight;
        /// Flies on by a frame's time (at most a quarter of a second) with
        /// the controls held: elevator (nose up), ailerons (to the right)
        /// and rudder (to the right) from -1 to 1 over the trimmed flight,
        /// throttle from 0 to 1.
        fn advance(
            self: &mut ViewFlight,
            seconds: f64,
            elevator: f64,
            ailerons: f64,
            rudder: f64,
            throttle: f64,
        ) -> FlightFrame;
        fn now(self: &ViewFlight) -> FlightFrame;
        /// Back to the start.
        fn reset(self: &mut ViewFlight);
        fn set_paused(self: &mut ViewFlight, paused: bool);
        fn start_throttle(self: &ViewFlight) -> f64;
        /// Whether a throttle does anything.
        fn has_propeller(self: &ViewFlight) -> bool;
        /// Why the aircraft could not be balanced at the start; empty when
        /// it is.
        fn no_balance(self: &ViewFlight) -> String;
        /// A `simulation_flight` query prepared: `run` flies it on any
        /// thread and answers as the query, `cancel` stops it soon after,
        /// `progress` is the share flown.
        fn prepare_simulation_flight(self: &Document, request: &str)
        -> Result<Box<ScriptedFlight>>;
        type ScriptedFlight;
        fn run(self: &ScriptedFlight) -> Result<String>;
        fn cancel(self: &ScriptedFlight);
        fn progress(self: &ScriptedFlight) -> f64;

        // A parameter's range of a flow study (mitcad#6123,
        // simulation_range.rs).
        /// A `solve_simulation_range` command prepared with a copy of the
        /// design; refused in words. The design is not changed and the
        /// document stays free while it runs.
        fn prepare_simulation_range(self: &Document, request: &str)
        -> Result<Box<SimulationRange>>;
        type SimulationRange;
        /// Solves the steps in turn on any thread and answers as the
        /// command; a cancelled range answers with the finished steps.
        fn run(self: &SimulationRange) -> Result<String>;
        fn cancel(self: &SimulationRange);
        /// JSON: done, steps, fraction, seconds_left (null at first).
        fn progress(self: &SimulationRange) -> String;

        // A study's mesh before its solve (mitcad#6149, simulation_mesh.rs).
        /// A `mesh_simulation_study` command prepared (its fields); refused
        /// in words. The document stays free while it runs.
        fn prepare_simulation_mesh(
            self: &Document,
            request: &str,
        ) -> Result<Box<SimulationMeshing>>;
        type SimulationMeshing;
        /// Meshes on any thread and answers as the command.
        fn run(self: &SimulationMeshing) -> Result<String>;
        fn cancel(self: &SimulationMeshing);
        /// JSON (mitcad#6747): bodies, done, the body under way with the
        /// mesher's step and its round, about_elements; null when the
        /// study's mesh is taken as it is.
        fn progress(self: &SimulationMeshing) -> String;
        /// A `simulation_mesh_estimate` query prepared with copies of the
        /// bodies (its fields); refused in words.
        fn prepare_simulation_mesh_estimate(
            self: &Document,
            request: &str,
        ) -> Result<Box<SimulationMeshEstimate>>;
        type SimulationMeshEstimate;
        /// Counts the elements on any thread and answers as the query.
        fn run(self: &SimulationMeshEstimate) -> String;

        // The GPU of a study's solve (mitcad#3882).
        /// Why the GPU stopped last while a study was solved, or that its
        /// memory was full, in the device's own words, for the log; taken,
        /// and empty when neither has happened since.
        fn take_gpu_fault() -> String;

        // Stopping a mesh estimate (mitcad#6426).
        /// Asks a running `run` to stop soon; the bodies it did not count
        /// are refused.
        fn cancel(self: &SimulationMeshEstimate);
    }

    // Look At on a plane or a planar face (mitcad#6565, look_at.rs).

    /// How the view shows a plane it looks straight at, unit vectors in the
    /// design's coordinates.
    struct UprightView {
        /// The plane's normal towards the eye.
        normal: [f64; 3],
        /// The screen's up.
        up: [f64; 3],
    }

    extern "Rust" {
        /// The view a new upright sketch opens in on the plane with the
        /// unit normal x, y, z in the design: the design's +Z up, +Y up on
        /// a horizontal plane, from the normal's side. `plane`: an origin
        /// plane's id (`xz` is seen from the design's front); any other
        /// plane's or none changes nothing.
        fn upright_view(plane: &str, x: f64, y: f64, z: f64) -> UprightView;
    }

    // The free memory given back after a large selection (mitcad#6488,
    // selection_memory.rs).

    /// The process's resident memory in MiB before and after the free
    /// memory was given back; `given` false when there was no need.
    struct SelectionMemory {
        given: bool,
        before_mib: u64,
        after_mib: u64,
    }

    extern "Rust" {
        /// Gives the memory the C library's allocator holds free back to
        /// the system when the process has grown by 64 MiB or more since
        /// the last time (and the first time); Linux with glibc only,
        /// nothing elsewhere.
        fn give_back_selection_memory() -> SelectionMemory;
    }
}

// Look At's view of a plane (mitcad#6565).
mod look_at;
use look_at::upright_view;

// AI assistant content (mitcad#5776): the store and checks for the
// application.
mod agent_content;
use agent_content::{
    AgentApprovals, agent_all_approved, agent_content_command, agent_content_usage,
    agent_design_source, agent_drawing_withheld, agent_filter_comments, agent_instructions_answer,
    agent_instructions_digest, agent_own_items, agent_pending_counts, agent_project_source,
    agent_waiting_on, new_agent_approvals,
};

// A study's mesh before its solve (mitcad#6149).
mod simulation_mesh;
use simulation_mesh::{SimulationMeshEstimate, SimulationMeshing};

// Why the GPU stopped, for the application's log (mitcad#3882).
fn take_gpu_fault() -> String {
    mitcad_model_api::take_gpu_fault().unwrap_or_default()
}

// A parameter's range of a flow study (mitcad#6123).
mod simulation_range;
use simulation_range::SimulationRange;

// Test flights (mitcad#6077).
mod flight;
use flight::{ScriptedFlight, ViewFlight};

// The check before mitcad-cli replaces a design file (mitcad#5703).
mod write_guard;
use write_guard::guard_design_writes;

/// The document of the application and `mitcad-cli`.
///
/// SAFETY (threads): C++ may hand a `Box<Document>` from one thread to
/// another, which CXX does not check (`Document` is not `Send`: its shapes
/// are `SharedPtr`s to C++ objects). The application computes on a worker
/// thread (P7, `jobs.rs`, `app/framework/ModelWorker.hpp`): a document
/// crosses threads only as a handover, used by one thread at a time and
/// passed through a mutex, which orders what one thread did before what the
/// other does next. The model keeps no thread-local state. The reference
/// counts of shapes (`shared_ptr`, OCCT handles) are atomic, so the other
/// thread may go on holding shapes of earlier results (shown bodies) and
/// drawing what it made of them before, but it does not read them while
/// the document computes: OCCT's algorithms set flags on the sub-shapes of
/// their inputs, which earlier results share, and OCCT keeps a face's
/// triangulation in the face (ThreadSanitizer finds the flag writes). The
/// caches of `geometry::Shape` are locked. This is the reasoning of
/// `f3d_import::Handover` (`core/ffi-imports`).
///
/// It holds the imports' document, whose methods the imports are, and is
/// the model's document through it. CXX takes only a type of this crate.
pub struct Document(mitcad_ffi_imports::Document);

impl Document {
    fn boxed(model: Model) -> Box<Self> {
        Box::new(Self(mitcad_ffi_imports::Document(model)))
    }
}

fn new_document() -> Box<Document> {
    Document::boxed(mitcad_model::Document::new(OcctKernel))
}

fn unsolved_script(json: &str) -> Result<String, ApiError> {
    Ok(mitcad_model_api::script_export::unsolved_script(json)?.unwrap_or_default())
}

/// A new, empty design as File > New makes it (mitcad#220): the root and an
/// empty component Component1, active, both with the general defaults
/// (mitcad#421).
fn new_design_document() -> Box<Document> {
    Document::boxed(mitcad_model::Document::new_design(OcctKernel))
}

/// A new, empty design in the length unit named (the application's default
/// units for new designs, mitcad#1036).
fn new_design_document_in(unit: &str) -> Result<Box<Document>, String> {
    let length = mitcad_model::file::parse_length_unit(unit)?;
    Ok(Document::boxed(mitcad_model::Document::new_design_in(
        OcctKernel, length,
    )))
}

fn new_design_document_from_preset(unit: &str, preset: &str) -> Result<Box<Document>, String> {
    let length = mitcad_model::file::parse_length_unit(unit)?;
    let preset = mitcad_model::policy::DesignPreset::from_id(preset)
        .ok_or_else(|| format!("{preset} is not a design preset"))?;
    Ok(Document::boxed(
        mitcad_model::Document::new_design_from_preset(OcctKernel, length, preset),
    ))
}

fn new_design_document_with(
    unit: &str,
    preset: &str,
    sketch_display: &str,
    ground_first: bool,
    material: &str,
) -> Result<Box<Document>, String> {
    let length = mitcad_model::file::parse_length_unit(unit)?;
    // A built-in preset or the user's own one (mitcad#4973).
    let start = if preset.is_empty() {
        mitcad_model::project_policy::StartPreset::BuiltIn(
            mitcad_model::policy::DesignPreset::Hybrid,
        )
    } else {
        mitcad_model::project_policy::start_preset(preset, None)
            .ok_or_else(|| format!("{preset} is not a design preset"))?
    };
    let display = mitcad_model::SketchDisplay::from_json_text(sketch_display)?;
    // Its root's default material (mitcad#6570).
    if let Some(material) = mitcad_model::StartMaterial::find(material)? {
        return Ok(Document::boxed(
            mitcad_model::Document::new_design_with_material(
                OcctKernel,
                length,
                start,
                &display,
                ground_first,
                Some(&material),
            ),
        ));
    }
    Ok(Document::boxed(match start {
        // Its first component grounded (mitcad#6033).
        start if ground_first => {
            mitcad_model::Document::new_design_start(OcctKernel, length, start, &display, true)
        }
        mitcad_model::project_policy::StartPreset::BuiltIn(preset) => {
            mitcad_model::Document::new_design_with(OcctKernel, length, preset, &display)
        }
        start => mitcad_model::Document::new_design_for(OcctKernel, length, start, &display),
    }))
}

fn new_design_material_problem(key: &str) -> String {
    mitcad_model::StartMaterial::find(key)
        .err()
        .unwrap_or_default()
}

fn design_preset_of_file(path: &str) -> Result<String, String> {
    let preset = mitcad_model::file::design_preset_of_file(std::path::Path::new(path))?;
    Ok(preset.map_or_else(String::new, |p| p.id().to_owned()))
}

/// The temperature unit the user prefers (mitcad#1213).
/// Preferences' folders for the variables of boards' 3D model paths
/// (mitcad#3110): a JSON object of names and folders.
fn set_board_model_folders(json: &str) -> Result<(), String> {
    let folders: std::collections::BTreeMap<String, String> = if json.trim().is_empty() {
        std::collections::BTreeMap::new()
    } else {
        serde_json::from_str(json).map_err(|e| {
            format!("the 3D model folders are not an object of names and folders: {e}")
        })?
    };
    mitcad_model::set_board_model_folders(folders);
    Ok(())
}

fn set_temperature_unit(unit: &str) -> Result<(), String> {
    let unit = mitcad_model::material_units::TemperatureUnit::from_id(unit)
        .ok_or_else(|| format!("{unit} is no temperature unit: C or F"))?;
    mitcad_model::material_units::set_preferred_temperature(unit);
    Ok(())
}

/// Preferences › Sketch › Hide a sketch when a feature uses it
/// (mitcad#2393, mitcad#3414): the index of the mode in
/// `UsedSketchHiding::ALL`; All features unless the application set
/// another.
static USED_SKETCH_HIDING: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);

fn set_used_sketch_hiding(mode: &str) {
    use mitcad_model::UsedSketchHiding;
    let mode = UsedSketchHiding::from_id(mode).unwrap_or_default();
    let index = UsedSketchHiding::ALL
        .iter()
        .position(|m| *m == mode)
        .unwrap_or_default();
    USED_SKETCH_HIDING.store(index as u8, std::sync::atomic::Ordering::Relaxed);
}

fn current_used_sketch_hiding() -> mitcad_model::UsedSketchHiding {
    let index = USED_SKETCH_HIDING.load(std::sync::atomic::Ordering::Relaxed);
    mitcad_model::UsedSketchHiding::ALL
        .get(usize::from(index))
        .copied()
        .unwrap_or_default()
}

fn used_sketch_hiding() -> String {
    current_used_sketch_hiding().id().to_owned()
}

/// Preferences › Design › Ground first component (mitcad#6033): off
/// unless the application set it.
static GROUND_FIRST_COMPONENT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn set_ground_first_component(on: bool) {
    GROUND_FIRST_COMPONENT.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn new_demo_document() -> Box<Document> {
    let mut document = new_document();
    let region = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    let commands = format!(
        r#"[{{"cmd": "sketch.create"}},
            {{"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
              "width": 60, "height": 40}},
            {{"cmd": "add_feature", "def": {{"type": "extrude",
              "profiles": [{{"sketch": "F1", "region": "{region}"}}],
              "extent": {{"type": "distance", "distance": 20}}, "operation": "new_body"}}}}]"#
    );
    mitcad_ffi_commands::command(&mut document.0, &commands).expect("the demo commands are valid");
    document
}

fn load_document(json: &str) -> Result<Box<Document>, mitcad_model::FileError> {
    mitcad_ffi_commands::from_json(json).map(Document::boxed)
}

fn process_cpu_ms() -> f64 {
    mitcad_test_time::process_cpu_time().map_or(-1.0, |time| time.as_secs_f64() * 1e3)
}

fn load_design(path: &str) -> Result<Box<Document>, mitcad_model::DesignError> {
    mitcad_ffi_commands::load_design(std::path::Path::new(path)).map(Document::boxed)
}

fn linked_designs(bring: bool) -> mitcad_model_commands::file::LinkedDesigns {
    if bring {
        mitcad_model_commands::file::LinkedDesigns::Bring
    } else {
        mitcad_model_commands::file::LinkedDesigns::Keep
    }
}

fn copied_files(copied: mitcad_model_commands::file::CopiedDesign) -> ffi::CopiedDesignFiles {
    ffi::CopiedDesignFiles {
        links_not_followed: copied.links_not_followed,
        brought: path_texts(copied.brought.into_iter().map(|(_, to)| to)),
    }
}

fn path_texts(paths: impl IntoIterator<Item = std::path::PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

fn duplicate_design(
    source: &str,
    path: &str,
    bring_linked: bool,
) -> Result<ffi::CopiedDesignFiles, mitcad_model::DesignError> {
    mitcad_ffi_commands::duplicate_file(
        std::path::Path::new(source),
        std::path::Path::new(path),
        linked_designs(bring_linked),
    )
    .map(copied_files)
}

fn designs_to_bring_from(source: &str, path: &str) -> Result<Vec<String>, ApiError> {
    mitcad_model::designs_to_bring(std::path::Path::new(source), std::path::Path::new(path))
        .map(path_texts)
        .map_err(|e| ApiError(e.to_string()))
}

fn designs_linking(path: &str) -> Result<Vec<String>, ApiError> {
    mitcad_model::designs_linking(std::path::Path::new(path))
        .map(path_texts)
        .map_err(|e| ApiError(e.to_string()))
}

fn load_document_at(json: &str, path: &str) -> Result<Box<Document>, mitcad_model::FileError> {
    mitcad_ffi_commands::from_json_at(json, std::path::Path::new(path)).map(Document::boxed)
}

/// What the memory guard takes a command for, for the words of its refusal:
/// a file's import says so (mitcad#2032), a sketch edit's advises freeing
/// memory (mitcad#2437). None: not stopped by the guard. Undo and redo take
/// back states whose results the cache mostly keeps, and they put back what
/// a refused command array changed (mitcad#689); nor are the file's
/// bookkeeping after a save and the commands that take work back or free
/// memory stopped (mitcad#4281: a refused `mark_saved` after Save ended the
/// application).
fn guarded_as(command: &serde_json::Value) -> Option<GuardedWork> {
    match command.get("cmd").and_then(|c| c.as_str()) {
        Some(c) if mitcad_model::monitor::memory_guard::unguarded(c) => None,
        Some("import_file") => Some(GuardedWork::Import),
        Some(c) if c.starts_with("sketch.") || c.starts_with("sketch3d.") => {
            Some(GuardedWork::Sketch)
        }
        _ => Some(GuardedWork::Command),
    }
}

/// A refusal as the application reads it (mitcad#1612,
/// `docs/ui-conventions.md` "What a message says"): the names, ids and
/// coordinates an older text gives taken out of its message into its
/// places and its detail ([`mitcad_model::notice::FeatureError::from_text`];
/// a refusal that has its own tail keeps it). The application shows the
/// text before the tail; the log and the MCP, which reads the model
/// directly, keep the names. A sketch refusal's conflicts line stays last
/// (mitcad#1566).
fn placed_refusal(error: ApiError) -> ApiError {
    const CONFLICTS: &str = "\n[conflicts: ";
    let (head, trailer) = match error.0.rfind(CONFLICTS) {
        Some(at) => error.0.split_at(at),
        None => (error.0.as_str(), ""),
    };
    ApiError(format!(
        "{}{trailer}",
        mitcad_model::notice::FeatureError::from_text(head).text()
    ))
}

fn init_project(dir: &str) -> Result<String, ApiError> {
    let (project, written) = mitcad_model::Project::init(std::path::Path::new(dir))
        .map_err(|e| ApiError(format!("cannot make {dir} a project: {e}")))?;
    Ok(serde_json::json!({
        "root": project.root().to_string_lossy(),
        "written": written,
    })
    .to_string())
}

/// A design file format by its name in `save_design`.
fn design_format(format: &str) -> Result<mitcad_model::FileFormat, ApiError> {
    use mitcad_model::FileFormat;
    match format {
        "auto" => Ok(FileFormat::Auto),
        "single" => Ok(FileFormat::Single),
        "project" => Ok(FileFormat::Project),
        other => Err(ApiError(format!("unknown design file format “{other}”"))),
    }
}

fn find_project(path: &str) -> String {
    mitcad_model::Project::find(std::path::Path::new(path))
        .map(|project| project.root().to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn shared(shape: Option<&SharedPtr<Shape>>) -> SharedPtr<Shape> {
    shape.cloned().unwrap_or_else(SharedPtr::null)
}

/// The user's own design presets (mitcad#4973).
fn set_own_design_presets(json: &str) -> Result<(), String> {
    let value: serde_json::Value = if json.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(json).map_err(|e| format!("own presets are not JSON: {e}"))?
    };
    let presets = mitcad_model::project_policy::presets_from_any(&value)?;
    mitcad_model::project_policy::set_own_presets(presets);
    Ok(())
}

/// The user's own design presets as saved (mitcad#5953): read and handed
/// to the model as `set_own_design_presets` does, a preset whose name a
/// built-in preset has taken since kept under a new name. Returns
/// `{"renamed": [{"from", "to"}]}`.
fn read_own_design_presets(json: &str) -> Result<String, String> {
    let value: serde_json::Value = if json.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(json).map_err(|e| format!("own presets are not JSON: {e}"))?
    };
    let (presets, renamed) = mitcad_model::project_policy::stored_presets_from_any(&value)?;
    mitcad_model::project_policy::set_own_presets(presets);
    let renamed: Vec<serde_json::Value> = renamed
        .iter()
        .map(|r| serde_json::json!({"from": r.from, "to": r.to}))
        .collect();
    Ok(serde_json::json!({ "renamed": renamed }).to_string())
}

impl Document {
    /// The design policy of the project `path` is in (mitcad#4973).
    fn use_project_policy(&mut self, path: &str) -> Result<String, ApiError> {
        let policy = mitcad_model::project_policy::of_file(std::path::Path::new(path));
        self.0.set_project_policy(policy);
        mitcad_ffi_queries::query(&self.0, r#"{"query": "project_policy"}"#)
    }

    fn to_json(&self) -> String {
        self.0.to_json()
    }

    fn to_json_with_marker(&self, marker: usize) -> String {
        self.0.to_json_with_marker(marker)
    }

    fn save_design(&self, path: &str, format: &str) -> Result<String, ApiError> {
        self.0
            .save_file(std::path::Path::new(path), design_format(format)?)
            .map_err(|e| ApiError(e.to_string()))
    }

    fn save_design_stamped(
        &self,
        path: &str,
        format: &str,
        preview: &[u8],
    ) -> Result<String, ApiError> {
        // A picture that is no preview (empty, no PNG, too large) leaves
        // the design the one it has: the save itself goes on.
        let preview = mitcad_model::file::DesignPreview::from_png(preview).ok();
        self.0
            .save_file_previewed(
                std::path::Path::new(path),
                design_format(format)?,
                &mitcad_model::SaveStamp::now(),
                preview,
            )
            .map_err(|e| ApiError(e.to_string()))
    }

    fn save_design_as_stamped(
        &mut self,
        previous: &str,
        path: &str,
        format: &str,
        preview: &[u8],
    ) -> Result<String, ApiError> {
        let preview = mitcad_model::file::DesignPreview::from_png(preview).ok();
        self.0
            .save_file_as_previewed(
                std::path::Path::new(previous),
                std::path::Path::new(path),
                design_format(format)?,
                &mitcad_model::SaveStamp::now(),
                preview,
            )
            .map_err(|e| ApiError(e.to_string()))
    }

    fn set_session_time(&self, open_seconds: u64, active_seconds: u64) {
        self.0.set_session_time(mitcad_model::SessionTime {
            open_seconds,
            active_seconds,
        });
    }

    fn continue_session(&self, before: &Document) {
        self.0.continue_session(&before.0);
    }

    fn save_design_copy(
        &mut self,
        previous: &str,
        path: &str,
        format: &str,
        bring_linked: bool,
    ) -> Result<ffi::CopiedDesignFiles, ApiError> {
        self.0
            .save_copy(
                std::path::Path::new(previous),
                std::path::Path::new(path),
                design_format(format)?,
                linked_designs(bring_linked),
            )
            .map(copied_files)
            .map_err(|e| ApiError(e.to_string()))
    }

    fn designs_to_bring(&self, previous: &str, path: &str) -> Result<Vec<String>, ApiError> {
        self.0
            .designs_to_bring(std::path::Path::new(previous), std::path::Path::new(path))
            .map(path_texts)
            .map_err(|e| ApiError(e.to_string()))
    }

    fn load_warnings(&self) -> Vec<String> {
        self.0.load_warnings().to_vec()
    }

    /// Model commands, and `import_f3d`, `import_fcstd` and `import_ipt`,
    /// which need the file's bodies built here (one command, or among an
    /// array). A refusal as the application reads it ([`placed_refusal`]).
    fn command(&mut self, json: &str) -> Result<String, ApiError> {
        self.command_answer(json).map_err(placed_refusal)
    }

    fn command_answer(&mut self, json: &str) -> Result<String, ApiError> {
        let value: Option<serde_json::Value> = serde_json::from_str(json).ok();
        let is_import = |v: &serde_json::Value| {
            matches!(
                v.get("cmd").and_then(|c| c.as_str()),
                Some(
                    "import_f3d"
                        | "import_fcstd"
                        | "import_ipt"
                        | "import_iam"
                        | "import_ifc"
                        | "import_rvt"
                        | "import_solidcraft"
                        | "import_dwg"
                        | "import_3dm"
                        | "import_sldprt"
                        | "import_xt"
                        | "import_par"
                        // A missing file of an .iam import located later
                        // (mitcad#2658): imported into its component.
                        | "locate_missing_file"
                )
            )
        };
        let work = value
            .as_ref()
            .map_or(Some(GuardedWork::Command), guarded_as);
        // The user's preference which features hide a sketch when they
        // first use it (mitcad#2393, mitcad#3414), for the commands a person or an
        // agent gives; a file's import replays its design as the file
        // has it, with the model's default.
        let imports = match &value {
            Some(v @ serde_json::Value::Object(_)) => is_import(v),
            Some(serde_json::Value::Array(commands)) => commands.iter().any(is_import),
            _ => false,
        };
        self.0.set_used_sketch_hiding(if imports {
            mitcad_model::UsedSketchHiding::default()
        } else {
            current_used_sketch_hiding()
        });
        // Ground first component (mitcad#6033), for the commands a person
        // or an agent gives; a file's import, also one of `import_file`
        // into an empty design, takes the file's design as it is.
        let file_import = |v: &serde_json::Value| {
            is_import(v) || v.get("cmd").and_then(|c| c.as_str()) == Some("import_file")
        };
        let any_import = match &value {
            Some(v @ serde_json::Value::Object(_)) => file_import(v),
            Some(serde_json::Value::Array(commands)) => commands.iter().any(file_import),
            _ => false,
        };
        self.0.set_ground_first_component(
            !any_import && GROUND_FIRST_COMPONENT.load(std::sync::atomic::Ordering::Relaxed),
        );
        // A live agent's print import (mitcad#4404): read only from the
        // folders for designs the application gave it.
        if let Some(command) = value.as_ref().filter(|v| mcp::is_folder_print_import(v)) {
            return self.folder_print_import(command.clone());
        }
        // A live agent's URDF package (mitcad#6158): each file checked
        // against the folders for designs before the first is written.
        if let Some(command) = value.as_ref().filter(|v| mcp::is_folder_package_export(v)) {
            return self.folder_package_export(command.clone());
        }
        match value {
            Some(v) if is_import(&v) => {
                let mut result = self.import_command(v)?;
                result["recomputed"] = serde_json::json!(self.0.stats().evaluated.len());
                let first = self.0.stats().error;
                // What a person reads of it, its places (mitcad#1612); `error`
                // keeps the names and coordinates for agents.
                if let Some(first) = &first {
                    result["error_notice"] = first.notice().to_json();
                }
                result["error"] = serde_json::json!(first.map(|e| e.to_string()));
                Ok(result.to_string())
            }
            Some(serde_json::Value::Array(commands)) if commands.iter().any(is_import) => {
                let mut results = Vec::new();
                for (i, command) in commands.into_iter().enumerate() {
                    let result = if is_import(&command) {
                        self.import_command(command)
                    } else {
                        // Under the memory guard as it is alone
                        // (mitcad#6464).
                        self.model_command(&command.to_string(), guarded_as(&command))
                            .map(|r| serde_json::from_str(&r).expect("results are JSON"))
                    };
                    results.push(result.map_err(|e| ApiError(format!("commands[{i}]: {e}")))?);
                }
                Ok(serde_json::Value::Array(results).to_string())
            }
            _ => self.model_command(json, work),
        }
    }

    /// A command of the model's (none of the bridge's imports): for `work`
    /// under the memory guard where the process turned it on (mitcad#1480),
    /// for None without it ([`guarded_as`]).
    fn model_command(&mut self, json: &str, work: Option<GuardedWork>) -> Result<String, ApiError> {
        match work {
            Some(work) => self.guarded_command(json, work),
            None => mitcad_ffi_commands::command(&mut self.0, json),
        }
    }

    /// An `import_f3d`, `import_fcstd` or `import_ipt` command.
    fn import_command(
        &mut self,
        command: serde_json::Value,
    ) -> Result<serde_json::Value, ApiError> {
        let mut result = match command.get("cmd").and_then(|c| c.as_str()) {
            Some("import_fcstd") => self.0.import_fcstd_command(command),
            Some("import_ipt") => self.0.import_ipt_command(command),
            Some("import_iam") => self.0.import_iam_command(command),
            Some("import_ifc") => self.0.import_ifc_command(command),
            Some("import_rvt") => self.0.import_rvt_command(command),
            Some("import_solidcraft") => self.0.import_solidcraft_command(command),
            Some("import_dwg") => self.0.import_dwg_command(command),
            Some("import_3dm") => self.0.import_3dm_command(command),
            Some("import_sldprt") => self.0.import_sldprt_command(command),
            Some("import_xt") => self.0.import_xt_command(command),
            Some("import_par") => self.0.import_par_command(command),
            Some("locate_missing_file") => self.0.locate_missing_file_command(command),
            _ => self.0.import_f3d_command(command),
        }?;
        // Every import's warnings as notices too (mitcad#1040), beside
        // those of its outcomes.
        mitcad_model::notice::add_notices(&mut result);
        // Every row of the report with its status, and the verdict
        // (mitcad#1893): the Import Report draws them, agents read them.
        mitcad_import::report_status::annotate(&mut result);
        Ok(result)
    }

    fn query(&self, json: &str) -> Result<String, ApiError> {
        let answer = mitcad_ffi_queries::query(&self.0, json).map_err(placed_refusal)?;
        // The caches' diagnostics (P7d) with the process's memory.
        Ok(result_store::with_process_memory(json, answer))
    }

    fn preview(&mut self, json: &str) -> Result<String, ApiError> {
        mitcad_ffi_commands::preview(&mut self.0, json).map_err(placed_refusal)
    }

    fn clear_preview(&mut self) {
        self.0.clear_preview();
    }

    fn run_script(&mut self, json: &str) -> Result<String, ApiError> {
        let results = mitcad_ffi_commands::run_script(&mut self.0, json, None)?;
        Ok(mitcad_model_api::script_notes(&results))
    }

    fn run_script_timings(&mut self, json: &str) -> Result<String, ApiError> {
        let mut times = String::new();
        let results = mitcad_ffi_commands::run_script(&mut self.0, json, Some(&mut times))?;
        times.push_str(&mitcad_model_api::script_notes(&results));
        Ok(times)
    }

    fn run_script_answers(&mut self, json: &str, timings: bool) -> Result<Vec<String>, ApiError> {
        let mut times = String::new();
        let answers = mitcad_ffi_commands::run_script_steps(
            &mut self.0,
            json,
            timings.then_some(&mut times),
        )?;
        let results = serde_json::Value::Array(answers.iter().flatten().cloned().collect());
        times.push_str(&mitcad_model_api::script_notes(&results.to_string()));
        let answers = answers
            .into_iter()
            .map(|a| a.unwrap_or(serde_json::Value::Null))
            .collect();
        Ok(vec![times, serde_json::Value::Array(answers).to_string()])
    }

    fn export_script(&self, upto: &str, path: &str) -> Result<String, ApiError> {
        use mitcad_model_api::script_export::script_text;
        let upto = (!upto.is_empty()).then_some(upto);
        let exported = mitcad_ffi_queries::export_script(&self.0, upto)?;
        let text = script_text(&exported.script);
        if path.is_empty() {
            return Ok(text);
        }
        std::fs::write(path, &text).map_err(|e| ApiError(format!("cannot write {path}: {e}")))?;
        let mut out = format!(
            "Exported {} features ({} steps) to {path}\n",
            exported.features,
            exported.script.len()
        );
        for line in &exported.omitted {
            out.push_str(&format!("Omitted: {line}\n"));
        }
        Ok(out)
    }

    fn script_round_trip(&self) -> Result<String, ApiError> {
        let found = mitcad_ffi_commands::script_round_trip(&self.0)?;
        Ok(match found.skipped {
            Some(why) => format!("Skipped: {why}"),
            None => found.report,
        })
    }

    fn report(&self, json: bool) -> Result<String, ApiError> {
        mitcad_ffi_queries::report(&self.0, json)
    }

    fn body_shape(&self, uid: &str) -> SharedPtr<Shape> {
        let uid: Option<BodyUid> = uid.parse().ok();
        shared(uid.and_then(|uid| self.0.body_shape(uid)))
    }

    fn body_shape_before(&self, feature: &str, uid: &str) -> SharedPtr<Shape> {
        let (Ok(feature), Ok(uid)) = (feature.parse::<FeatureUid>(), uid.parse::<BodyUid>()) else {
            return SharedPtr::null();
        };
        shared(self.0.body_before(feature, uid))
    }

    fn profile_shape(&self, sketch: &str, region: &str) -> SharedPtr<Shape> {
        use mitcad_model::Kernel;
        let (Ok(sketch), Ok(region)) = (sketch.parse::<FeatureUid>(), region.parse::<RegionKey>())
        else {
            return SharedPtr::null();
        };
        // A 3D sketch's profile out of its sketch plane (mitcad#7383).
        if let Some(found) = self.0.spatial_loop(sketch, &region) {
            return OcctKernel
                .profile(&found.frame, std::slice::from_ref(&found.region))
                .unwrap_or_else(|_| SharedPtr::null());
        }
        // Every piece of a region a sketch change split (mitcad#407).
        self.0
            .profile_pieces(sketch, &region)
            .and_then(|(frame, regions, _)| {
                let regions: Vec<_> = regions.into_iter().cloned().collect();
                OcctKernel.profile(&frame, &regions).ok()
            })
            .unwrap_or_else(SharedPtr::null)
    }

    fn profile_stamp(&self, sketch: &str, region: &str) -> String {
        let (Ok(sketch), Ok(region)) = (sketch.parse::<FeatureUid>(), region.parse::<RegionKey>())
        else {
            return String::new();
        };
        // A 3D sketch's profile out of its sketch plane (mitcad#7383), as
        // the `spatial_profiles` query hashes it.
        if let Some(found) = self.0.spatial_loop(sketch, &region) {
            return mitcad_model_api::profile_hash(&found.frame, &found.region);
        }
        // Each piece's hash (with the frame), as profile_shape takes them;
        // kept per sketch evaluation (mitcad#5714: asked on the window's
        // thread for every profile shape a panel's arrow or highlight takes).
        use mitcad_model::ProfileHashKind;
        self.0
            .kept_profile_hash(sketch, &region, ProfileHashKind::Pieces, || {
                let (frame, regions, _) = self.0.profile_pieces(sketch, &region)?;
                // A reference that means one region: that region's hash,
                // the `profiles` query's for the key (the region it
                // resolves to is the same), which a roll of the timeline's
                // job keeps as it reads the profiles.
                if let [only] = regions.as_slice() {
                    return self.0.kept_profile_hash(
                        sketch,
                        &region,
                        ProfileHashKind::Region,
                        || Some(mitcad_model_api::profile_hash(&frame, only)),
                    );
                }
                Some(
                    regions
                        .into_iter()
                        .map(|piece| mitcad_model_api::profile_hash(&frame, piece))
                        .collect::<Vec<_>>()
                        .join("|"),
                )
            })
            .unwrap_or_default()
    }

    fn preview_body_shape(&self, uid: &str) -> SharedPtr<Shape> {
        let uid: Option<BodyUid> = uid.parse().ok();
        shared(uid.and_then(|uid| self.0.preview_body(uid)))
    }

    fn preview_tool_shape(&self) -> SharedPtr<Shape> {
        shared(self.0.preview_tool())
    }

    fn preview_removed_shape(&self, index: usize) -> SharedPtr<Shape> {
        shared(self.0.preview_removed_shape(index))
    }

    fn analysis(&self, query: &str, json: bool) -> Result<String, ApiError> {
        mitcad_ffi_queries::analysis(&self.0, query, json)
    }

    fn analysis_shape(&self, request: &str) -> Result<SharedPtr<Shape>, ApiError> {
        Ok(mitcad_ffi_queries::analysis_shape(&self.0, request)?.unwrap_or_else(SharedPtr::null))
    }

    fn analysis_clips(&self, request: &str) -> Result<Box<ClippedBodies>, ApiError> {
        Ok(Box::new(ClippedBodies(mitcad_ffi_queries::analysis_clips(
            &self.0, request,
        )?)))
    }

    fn prepare_clips(&self, request: &str) -> Result<Box<PreparedClips>, ApiError> {
        Ok(Box::new(PreparedClips(mitcad_ffi_queries::prepare_clips(
            &self.0, request,
        )?)))
    }

    fn prepare_query(&self, request: &str) -> Result<Box<PreparedQuery>, ApiError> {
        Ok(Box::new(PreparedQuery(mitcad_ffi_queries::prepare_query(
            &self.0, request,
        )?)))
    }

    fn prepare_simulation_solve(&self, request: &str) -> Result<Box<SimulationSolve>, ApiError> {
        Ok(Box::new(SimulationSolve(
            mitcad_ffi_queries::prepare_simulation_solve(&self.0, request)?,
        )))
    }
}

/// The imports (`mitcad-ffi-imports`), handed on.
impl Document {
    fn add_base_feature(
        &mut self,
        shapes: &kernel::shape::ffi::ShapeList,
        json: &str,
    ) -> Result<String, ApiError> {
        self.0.add_base_feature(shapes, json)
    }

    fn import_f3d(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_f3d(path, json)
    }

    fn import_f3d_timeline(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_f3d_timeline(path, json)
    }

    fn import_fcstd(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_fcstd(path, json)
    }

    fn import_ipt(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_ipt(path, json)
    }

    fn import_iam(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_iam(path, json)
    }

    fn import_ifc(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_ifc(path, json)
    }

    fn import_rvt(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_rvt(path, json)
    }

    fn import_solidcraft(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_solidcraft(path, json)
    }

    fn import_dwg(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_dwg(path, json)
    }

    fn import_3dm(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_3dm(path, json)
    }

    fn import_sldprt(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_sldprt(path, json)
    }

    fn import_xt(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_xt(path, json)
    }

    fn import_par(&mut self, path: &str, json: &str) -> Result<String, ApiError> {
        self.0.import_par(path, json)
    }
}

/// `Document::prepare_clips` (mitcad#438).
pub struct PreparedClips(mitcad_model_api::PreparedClips<OcctKernel>);

impl PreparedClips {
    fn run(&self) -> Box<ClippedBodies> {
        Box::new(ClippedBodies(mitcad_ffi_queries::run_clips(&self.0)))
    }

    fn input(&self, index: usize) -> SharedPtr<Shape> {
        self.0
            .input(index)
            .map_or_else(SharedPtr::null, |(shape, _)| shape.clone())
    }

    fn detached(&self, index: usize) -> bool {
        self.0.input(index).is_some_and(|(_, detached)| detached)
    }
}

/// `Document::prepare_query` (mitcad#438).
pub struct PreparedQuery(mitcad_model_api::PreparedQuery<OcctKernel>);

impl PreparedQuery {
    fn run(&self) -> Result<String, ApiError> {
        Ok(mitcad_ffi_queries::run_query(&self.0)?.to_string())
    }
}

/// `Document::prepare_simulation_solve` (mitcad#1335).
pub struct SimulationSolve(mitcad_model_api::PreparedSolve);

impl SimulationSolve {
    fn run(&self) -> Result<String, ApiError> {
        Ok(self.0.run()?.to_string())
    }

    fn cancel(&self) {
        self.0.cancel();
    }

    fn progress(&self) -> String {
        self.0.progress().to_string()
    }

    fn topology_shape(&self) -> String {
        self.0.topology_shape().to_string()
    }

    fn nonlinear_increments(&self, from: usize) -> String {
        self.0.nonlinear_increments(from).to_string()
    }
}

/// `Document::analysis_clips`' results (mitcad#438).
pub struct ClippedBodies(Vec<Result<SharedPtr<Shape>, ApiError>>);

impl ClippedBodies {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn shape(&self, index: usize) -> SharedPtr<Shape> {
        match self.0.get(index) {
            Some(Ok(shape)) => shape.clone(),
            _ => SharedPtr::null(),
        }
    }

    fn error(&self, index: usize) -> String {
        match self.0.get(index) {
            Some(Err(error)) => error.to_string(),
            _ => String::new(),
        }
    }
}

/// `Document::prepare_profile` (mitcad#5257): a region's frame and pieces
/// as the geometry library takes them, owned (plain numbers and names), so
/// that its face is built without the document, on any thread.
pub struct PreparedProfile(
    Option<(
        kernel::profile::ffi::Frame,
        Vec<kernel::profile::ffi::Region>,
    )>,
);

impl Document {
    fn prepare_profile(&self, sketch: &str, region: &str) -> Box<PreparedProfile> {
        let (Ok(sketch), Ok(region)) = (sketch.parse::<FeatureUid>(), region.parse::<RegionKey>())
        else {
            return Box::new(PreparedProfile(None));
        };
        // A 3D sketch's profile out of its sketch plane (mitcad#7383).
        if let Some(found) = self.0.spatial_loop(sketch, &region) {
            return Box::new(PreparedProfile(Some((
                kernel::profile::frame(&found.frame),
                vec![kernel::profile::region(&found.region)],
            ))));
        }
        // Every piece of a region a sketch change split (mitcad#407), as
        // profile_shape takes them.
        Box::new(PreparedProfile(self.0.profile_pieces(sketch, &region).map(
            |(frame, regions, _)| {
                (
                    kernel::profile::frame(&frame),
                    regions.into_iter().map(kernel::profile::region).collect(),
                )
            },
        )))
    }
}

impl PreparedProfile {
    fn build(&self) -> SharedPtr<Shape> {
        // The call OcctKernel::profile makes for profile_shape.
        self.0
            .as_ref()
            .and_then(|(frame, regions)| kernel::profile::ffi::profile_shape(frame, regions).ok())
            .unwrap_or_else(SharedPtr::null)
    }
}

/// The projects' reads kept in a folder (mitcad#6128).
fn keep_project_reads_in(folder: &str, version: &str) {
    let folder = (!folder.is_empty()).then(|| std::path::PathBuf::from(folder));
    mitcad_vcs::projects::keep_reads_in(folder, version);
}

/// The point data folder swept (mitcad#3434, `sweep_point_data` of the
/// bridge), its answer as JSON.
fn sweep_point_data(recovery_dir: &str) -> String {
    let recovery = (!recovery_dir.is_empty()).then(|| std::path::Path::new(recovery_dir));
    let swept = mitcad_model::point_cloud_store::sweep(
        recovery,
        mitcad_model::point_cloud_store::SWEEP_GRACE,
    );
    serde_json::json!({
        "removed": swept.removed,
        "bytes": swept.bytes,
        "in_use": swept.in_use,
        "recoverable": swept.recoverable,
        "recent": swept.recent,
    })
    .to_string()
}
