// SPDX-License-Identifier: MIT
//! CAM's tools, libraries of posts and holes, outlines and simulation options, with
//! the stored types of [`mitcad_model::cam`] re-exported beside them.

// The speeds and feeds calculator's query fields.
pub mod cutting_data_file;
pub mod cutting_query;
pub mod hole_tools;
pub mod outline;
// The stock simulation's options (mitcad#1013, phase 3).
pub mod simulate;
pub mod templates;
// Turn Threading from the thread table: depths by form, partial-profile
// inserts, tapers (mitcad#2782).
pub mod threading;
// Tools placed on machines, read from and written to files (mitcad#2839).
pub mod tool_files;
// The design's version a setup sheet names (mitcad#7224).
pub mod sheet_version;
// What a Sanity Check is asked with (mitcad#8011).
pub mod sanity_check;

pub use mitcad_model::cam::*;
pub(crate) mod part_table {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::model_cam::{pack, unpack};
}
