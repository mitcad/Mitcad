// SPDX-License-Identifier: MIT
//! CAM on a document (docs/cam.md): the commands for machines, tools, setups
//! and operations, hole finding, turning, the playback, the stock and the
//! programs posted. A crate of its own above `mitcad-model` (mitcad#6409), so
//! that a change in a CAM command does not compile the model again.
//!
//! What the design file keeps of CAM (`CamState`) stays in the model
//! (`mitcad_model::cam`) and is re-exported by [`cam`], so that this crate is
//! the whole of CAM for its users; the toolpaths are `mitcad-cam`'s. The
//! document's CAM methods are extension traits of
//! [`Document`](mitcad_model::Document): import the [`prelude`] to call them.

// The tests: the model code they reach, compiled for the mock kernel in the
// support crate, is linked from there instead of compiled again
// (mitcad#3741, core/model-tests/README.md).
#[cfg(test)]
use mitcad_model_tests_support as _;

#[allow(unused_imports)]
pub(crate) use mitcad_model::{BodyThreads, Document, FaceThreads, thread_mates, thread_words};
// The threads this design's features gave its walls, by the walls' names
// (mitcad#7247, mitcad#7251).
#[allow(unused_imports)]
pub(crate) use mitcad_model::{
    ThreadStart, WallThread as OwnThread, WallThreads, wall_under_thread,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::internal::{fingerprint, sha256};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::kernel::Curve3;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::profile::{ProfileRegion, SketchFrame};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::{datum, ids, kernel, notice, profile, topo, transform};
#[allow(unused_imports)]
pub(crate) use mitcad_sketch as sketch;
pub(crate) mod assembly {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::assembly::inverse;
}
pub mod cam;
pub mod document;
pub(crate) mod exchange {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model_base::exchange::{
        BodyKind, FaceMeshes, ImportBody, MeshTolerance, ReadOptions, TriangleMesh,
    };
}
pub(crate) mod features {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::features::FeatureDef;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::features::router_edge::RouterRun;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::features::thread_table::ThreadData;
    #[allow(unused_imports)]
    pub(crate) use mitcad_model_base::occurrence::OccurrencePath;
    pub(crate) mod geom_ref {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::features::geom_ref::GeomRef;
    }
    pub(crate) mod thread_table {
        #[allow(unused_imports)]
        pub(crate) use mitcad_model::features::thread_table::{
            ThreadData, ThreadStandard, check_side, lookup, straight_tap_drill,
            trapezoidal_crest_clearance,
        };
    }
}
pub(crate) mod file {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::model_cam::{
        load_state_at, single_file, write_atomically,
    };
}
#[cfg(test)]
pub(crate) use mitcad_model_testkit as testing;

/// The CAM commands and queries of a [`Document`](mitcad_model::Document):
/// import them to call them.
pub mod prelude {
    pub use crate::document::cam::CamCommands;
    pub use crate::document::cam::auto_values::CamAutoValuesCommands;
    pub use crate::document::cam::chain::CamChainCommands;
    pub use crate::document::cam::contour_sides::CamContourSidesCommands;
    pub use crate::document::cam::cutters::{CamCuttersCommands, CutterFor};
    pub use crate::document::cam::cutting_calc::CamCuttingCalcCommands;
    pub use crate::document::cam::depths::CamDepthsCommands;
    pub use crate::document::cam::edge_path::CamEdgePathCommands;
    pub use crate::document::cam::fixture_library::CamFixtureLibraryCommands;
    pub use crate::document::cam::fixtures::CamFixturesCommands;
    pub use crate::document::cam::heights::CamHeightsCommands;
    pub use crate::document::cam::holes::CamHolesCommands;
    pub use crate::document::cam::holes::CamHolesCommands2;
    pub use crate::document::cam::library_items::{CamLibraryItemsCommands, CopyTo};
    pub use crate::document::cam::my_post::CamMyPostCommands;
    pub use crate::document::cam::nest::CamNestCommands;
    pub use crate::document::cam::part_check::CamPartCheckCommands;
    pub use crate::document::cam::part_holders::CamPartHoldersCamStateCommands;
    pub use crate::document::cam::part_holders::{CamPartHoldersCommands, LibrarySaveTo};
    pub use crate::document::cam::paste::CamPasteCommands;
    pub use crate::document::cam::playback::CamPlaybackCommands;
    pub use crate::document::cam::router::CamRouterCommands;
    pub use crate::document::cam::sanity_check::CamSanityCheckCommands;
    pub use crate::document::cam::setup_sheet::CamSetupSheetCommands;
    pub use crate::document::cam::simulate::CamSimulateCommands;
    pub use crate::document::cam::sort::CamSortCommands;
    pub use crate::document::cam::table::CamTableCommands;
    pub use crate::document::cam::templates::CamTemplatesCommands;
    pub use crate::document::cam::timeline::CamTimelineCommands;
    pub use crate::document::cam::tool_bodies::CamToolBodiesCommands;
    pub use crate::document::cam::tool_libraries::CamToolLibrariesCommands;
    pub use crate::document::cam::tool_split::CamToolSplitCommands;
    pub use crate::document::cam::tools::CamToolsCommands;
    pub use crate::document::cam::turning::CamTurningCommands;
    pub use crate::document::cam::typed_text::CamTypedTextCommands;
}

/// Every method of this crate, for its own files (some are called in their own
/// file only).
#[allow(unused_imports)]
pub(crate) mod ops {
    pub(crate) use crate::document::cam::CamOps;
    pub(crate) use crate::document::cam::auto_values::CamAutoValuesOps;
    pub(crate) use crate::document::cam::bore::CamBoreOps;
    pub(crate) use crate::document::cam::boundary::CamBoundaryOps;
    pub(crate) use crate::document::cam::chain::CamChainOps;
    pub(crate) use crate::document::cam::cleared_top::CamClearedTopOps;
    pub(crate) use crate::document::cam::contour_part::CamContourPartOps;
    pub(crate) use crate::document::cam::contour_sides::CamContourSidesOps;
    pub(crate) use crate::document::cam::covered_faces::CamCoveredFacesOps;
    pub(crate) use crate::document::cam::cutting_calc::CamCuttingCalcOps;
    pub(crate) use crate::document::cam::deburr::CamDeburrOps;
    pub(crate) use crate::document::cam::deburr::below::CamDeburrBelowOps;
    pub(crate) use crate::document::cam::depths::CamDepthsOps;
    pub(crate) use crate::document::cam::depths::edges::CamDepthsEdgesOps;
    pub(crate) use crate::document::cam::drill_hops::CamDrillHopsOps;
    pub(crate) use crate::document::cam::drilled_first::CamDrilledFirstOps;
    pub(crate) use crate::document::cam::fixture_library::CamFixtureLibraryOps;
    pub(crate) use crate::document::cam::fixtures::CamFixturesOps;
    pub(crate) use crate::document::cam::holes::CamHolesOps;
    pub(crate) use crate::document::cam::holes::CamHolesOps2;
    pub(crate) use crate::document::cam::horizontal::CamHorizontalOps;
    pub(crate) use crate::document::cam::live::CamLiveOps;
    pub(crate) use crate::document::cam::live::CamLiveOps2;
    pub(crate) use crate::document::cam::model_threads::CamModelThreadsOps;
    pub(crate) use crate::document::cam::my_post::CamMyPostOps;
    pub(crate) use crate::document::cam::nest::CamNestOps;
    pub(crate) use crate::document::cam::not_roughed::CamNotRoughedOps;
    pub(crate) use crate::document::cam::part_holders::CamPartHoldersOps;
    pub(crate) use crate::document::cam::paste::CamPasteOps;
    pub(crate) use crate::document::cam::patterns::CamPatternsOps;
    pub(crate) use crate::document::cam::placed_tabs::CamPlacedTabsOps;
    pub(crate) use crate::document::cam::playback::CamPlaybackOps;
    pub(crate) use crate::document::cam::post_gate::CamPostGateOps;
    pub(crate) use crate::document::cam::round::CamRoundOps;
    pub(crate) use crate::document::cam::round_stock::CamRoundStockOps;
    pub(crate) use crate::document::cam::router::CamRouterOps;
    pub(crate) use crate::document::cam::setup_sheet::CamSetupSheetOps;
    pub(crate) use crate::document::cam::simulate::CamSimulateOps;
    pub(crate) use crate::document::cam::sketch_stock::CamSketchStockOps;
    pub(crate) use crate::document::cam::slope::CamSlopeOps;
    pub(crate) use crate::document::cam::stock_contours::CamStockContoursOps;
    pub(crate) use crate::document::cam::stock_contours::CamStockContoursOps2;
    pub(crate) use crate::document::cam::stock_contours::CamStockContoursOps3;
    pub(crate) use crate::document::cam::stock_material::CamStockMaterialOps;
    pub(crate) use crate::document::cam::templates::CamTemplatesOps;
    pub(crate) use crate::document::cam::texture::CamTextureOps;
    pub(crate) use crate::document::cam::thread_mill::CamThreadMillOps;
    pub(crate) use crate::document::cam::timeline::CamTimelineOps;
    pub(crate) use crate::document::cam::tool_changes::CamToolChangesOps;
    pub(crate) use crate::document::cam::tool_libraries::CamToolLibrariesOps;
    pub(crate) use crate::document::cam::trace::CamTraceOps;
    pub(crate) use crate::document::cam::turning::CamTurningOps;
    pub(crate) use crate::document::cam::typed_text::CamTypedTextOps;
    pub(crate) use crate::document::cam::v_carve::CamVCarveOps;
    pub(crate) use crate::document::cam::work_axes::CamWorkAxesOps;
    pub(crate) use crate::document::cam::work_zero_end::CamWorkZeroEndOps;
    pub(crate) use crate::prelude::*;
}
