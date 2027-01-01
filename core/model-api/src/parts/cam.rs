// SPDX-License-Identifier: MIT
//! CAM: setups, operations, machines and nests: a part of the api (`parts.rs`).

use crate::dispatch::CommandFamily;
use crate::*;

/// The queries answered here.
macro_rules! cam_queries {
    () => {
        Query::CamSetups { .. }
            | Query::CamSetupWork { .. }
            | Query::CamHeightOf { .. }
            | Query::CamOperations { .. }
            | Query::CamToolpaths { .. }
            | Query::CamPost { .. }
            | Query::CamPostSplit { .. }
            | Query::CamPointsPath { .. }
            | Query::CamHoles { .. }
            | Query::CamMachines { .. }
            | Query::CamDialects { .. }
            | Query::CamLibrary { .. }
            | Query::CamSimulate { .. }
            | Query::CamTimeline { .. }
            | Query::CamSetupSheet { .. }
            | Query::CamSetupSheetLabels { .. }
            | Query::CamSanityCheck { .. }
            | Query::CamHolePlan { .. }
            | Query::CamPlayback { .. }
            | Query::CamLatheCode { .. }
            | Query::CamToolShape { .. }
            | Query::CamHolders { .. }
            | Query::CamHolderFromBody { .. }
            | Query::CamToolBodies { .. }
            | Query::CamTable { .. }
            | Query::CamFixtures { .. }
            | Query::CamTableFromFile { .. }
            | Query::CamFixtureLibrary { .. }
            | Query::CamTemplates { .. }
            | Query::CamTemplatePlan { .. }
            | Query::CamAutoBottom { .. }
            | Query::CamThreadStandard { .. }
            | Query::CamTurnFace { .. }
            | Query::CamOperationAuto { .. }
            | Query::CamMyPostTemplate { .. }
            | Query::CamMyPostRead { .. }
            | Query::CamMyPostExport { .. }
            | Query::CamLibraryMachine { .. }
            | Query::CamToolUses { .. }
            | Query::CamToolLibraries { .. }
            | Query::CamCuttingData { .. }
            | Query::CamCribChanges { .. }
            | Query::CamDefaultTools { .. }
            | Query::CamCribGroups { .. }
            | Query::CamDesignToolChanges { .. }
            | Query::CamCuttingCalculate { .. }
            | Query::CamToolsRead { .. }
            | Query::CamToolsPlace { .. }
            | Query::CamToolsExport { .. }
            | Query::CamContourOutlines { .. }
            | Query::CamEdgeChain { .. }
            | Query::CamEdgePath { .. }
            | Query::CamItemUses { .. }
            | Query::CamCutters { .. }
            | Query::CamNests { .. }
    };
}
pub(crate) use cam_queries;

pub(super) fn answer<K: Kernel>(doc: &Document<K>, query: Query) -> Result<Value, ApiError> {
    Ok(match query {
        // CAM (mitcad#1013).
        Query::CamSetups => {
            let mut answer = doc.cam_setups_json();
            // A setup of a nest that is out of date says so
            // (mitcad#7222).
            cut_sheets::nest::mark_setups(doc, &mut answer);
            answer
        }
        Query::CamSetupWork(query) => cam::setup_work(doc, query)?,
        Query::CamHeightOf(query) => cam::height_of(doc, query)?,
        Query::CamOperations(query) => cam::operations(doc, &query)?,
        Query::CamToolpaths(query) => cam::toolpaths(doc, &query)?,
        Query::CamPost(query) => cam::post(doc, &query)?,
        Query::CamPostSplit(query) => cam::post_split(doc, &query)?,
        Query::CamPointsPath(query) => cam::points_path(doc, &query)?,
        Query::CamHoles(query) => cam::holes(doc, &query)?,
        Query::CamMachines => doc.cam_machines_json(),
        Query::CamDialects => cam::dialects(doc),
        Query::CamLibrary(query) => cam::library_json(doc, &query),
        // The stock simulation (mitcad#1013, phase 3).
        Query::CamSimulate(query) => cam::simulate(doc, query)?,
        Query::CamTimeline(query) => cam::timeline(doc, &query)?,
        Query::CamSetupSheet(query) => cam::setup_sheet(doc, &query)?,
        Query::CamSetupSheetLabels => doc.cam_setup_sheet_labels_json(),
        Query::CamSanityCheck(query) => doc.cam_sanity_check_json(&query)?,
        Query::CamHolePlan(query) => cam::hole_plan(doc, &query)?,
        Query::CamPlayback(query) => doc.cam_playback_json(&query)?,
        // A lathe tool's insert and holder (mitcad#2502).
        Query::CamLatheCode(query) => cam::lathe_code(&query),
        Query::CamToolShape(query) => cam::tool_shape(doc, &query)?,
        Query::CamHolders(query) => cam::holders(doc, &query)?,
        Query::CamHolderFromBody(query) => {
            doc.cam_holder_from_body_json(query.body, query.deviation)?
        }
        Query::CamToolBodies(query) => doc.cam_tool_bodies_json(&query.setup)?,
        Query::CamTable(query) => doc.cam_table_json(&query.setup)?,
        Query::CamFixtures(query) => doc.cam_fixtures_json(&query.setup)?,
        Query::CamTableFromFile(query) => doc.cam_table_from_file_json(&query.path, query.up)?,
        Query::CamFixtureLibrary(query) => cam::fixture_library(doc, &query)?,
        Query::CamTemplates(query) => cam::templates(doc, &query)?,
        Query::CamTemplatePlan(query) => cam::template_plan(doc, &query)?,
        // A CAM operation's Auto Bottom (mitcad#2792).
        Query::CamAutoBottom(query) => cam::auto_bottom(doc, query)?,
        // Turn Threading's panel (mitcad#2782).
        Query::CamThreadStandard(query) => threads::cam_thread_standard_json(&query)?,
        Query::CamTurnFace(query) => cam::turn_face(doc, &query)?,
        // A CAM operation panel's Auto values (mitcad#2813).
        Query::CamOperationAuto(query) => cam::operation_auto(doc, query)?,
        // Save as My Post's start (mitcad#2838).
        Query::CamMyPostTemplate(query) => cam::my_post_template(doc, &query)?,
        Query::CamMyPostRead(query) => cam::my_post_read(doc, &query)?,
        Query::CamMyPostExport(query) => cam::my_post_export(doc, &query)?,
        // Machines and Tools…' libraries and tool tables (mitcad#2839).
        Query::CamLibraryMachine(query) => cam::library_machine(doc, &query)?,
        Query::CamToolUses(query) => cam::tool_uses(doc, &query),
        Query::CamToolLibraries(query) => cam::tool_libraries(doc, &query),
        Query::CamCuttingData(query) => cam::cutting_data(doc, &query)?,
        Query::CamCribChanges(query) => cam::crib_changes(doc, &query)?,
        Query::CamDefaultTools(query) => cam::default_tools(doc, &query)?,
        Query::CamCribGroups(query) => cam::crib_groups(doc, &query)?,
        Query::CamDesignToolChanges(query) => cam::design_tool_changes(doc, &query)?,
        Query::CamCuttingCalculate(query) => cam::cutting_calculate(doc, &query)?,
        Query::CamToolsRead(query) => cam::tools_read(doc, &query)?,
        Query::CamToolsPlace(query) => cam::tools_place(doc, query),
        Query::CamToolsExport(query) => cam::tools_export(doc, &query)?,
        // A Contour's outlines and their arrows (mitcad#3018).
        Query::CamContourOutlines(query) => cam::contour_outlines(doc, query)?,
        // A contour's Select Chain (mitcad#3013).
        Query::CamEdgeChain(query) => cam::edge_chain(doc, &query)?,
        Query::CamEdgePath(query) => cam::edge_path(doc, &query)?,
        // The CAM libraries' items and cutters (mitcad#7226).
        Query::CamItemUses(query) => cam::item_uses(doc, &query)?,
        Query::CamCutters(query) => cam::cutters(doc, &query),
        // The nests (mitcad#3362).
        Query::CamNests => cut_sheets::nest::nests_json(doc),
        _ => return Err(super::no_arm("cam")),
    })
}

/// The families of commands run here; a new one is one row.
pub(super) fn families<K: Kernel>() -> Vec<CommandFamily<K>> {
    vec![
        // CAM setups, operations and machines (mitcad#1013, `cam.rs`).
        CommandFamily {
            names: crate::cam::CamCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::cam::run_cam_command(doc, parse(value, "command")?)
            },
        },
        // Parts nested on stock sheets, a setup per sheet and the job's
        // PDF (mitcad#3362, `cut_sheets/nest.rs`).
        CommandFamily {
            names: crate::cut_sheets::nest::NestCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::cut_sheets::nest::run(doc, parse(value, "command")?)
            },
        },
    ]
}
