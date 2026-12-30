// SPDX-License-Identifier: MIT
//! Importer tests on synthetic dumps with the mock kernel.
//!
//! This file only declares the test modules. [`support`] holds what several
//! of them share: the measuring mock kernel, the stored-geometry fixture
//! and the builders of the block design and of sketches. Every other module
//! holds the tests of one topic with the helpers only that topic uses. A
//! new test goes into the module of its topic; a helper that two modules
//! need goes into `support` (items `pub(super)`) and into the
//! `use support::{..}` list below, which lets every module reach it through
//! `use super::*`.

// The api and the model for the mock kernel, and the replay for it, come
// compiled from these crates instead of being compiled again here
// (mitcad#3741). No kernel of the tests' own: what one needs is a setting
// of the mock kernel (mitcad#6630).
use mitcad_model_tests_support as _;
use mitcad_model_tests_support_import as _;

#[allow(unused_imports)]
use mitcad_dump::Dump;
#[allow(unused_imports)]
use mitcad_model::testing::MockKernel;
#[allow(unused_imports)]
use mitcad_model::testing::MockShape;
#[allow(unused_imports)]
use mitcad_model::testing::replay::{
    SlowExtrusions, busy_call_for, edge_point, face_point, hash, slow_call, slow_call_for,
    without_uids,
};
#[allow(unused_imports)]
use mitcad_model::{
    BodyKind, BooleanOp, BooleanOutput, BoundingBox, Chamfer, EdgeName, ExtrudeFeatureSpec,
    ExtrudeSpec, FilletSet, KernelError, MassProperties, Plane,
};
#[allow(unused_imports)]
use mitcad_model::{Document, FeatureDef};
#[allow(unused_imports)]
use serde_json::{Value, json};

#[allow(unused_imports)]
use super::*;
// What the replay core's root uses, which these tests reached through
// `use super::*` while they were in the core's crate (mitcad#785).
#[allow(unused_imports)]
use mitcad_dump::{Detail, ItemState, TimelineItem};
#[allow(unused_imports)]
use mitcad_import_base::body_scope;
#[allow(unused_imports)]
use mitcad_import_base::scaffold::{self, substitute};
#[allow(unused_imports)]
use mitcad_import_replay::internal::ahead::Adding;
#[allow(unused_imports)]
use mitcad_import_replay::internal::retry::{Retry, Stay};
#[allow(unused_imports)]
use mitcad_import_replay::params::ParamMap;
#[allow(unused_imports)]
use mitcad_model::assembly::inverse;
#[allow(unused_imports)]
use mitcad_model::features::ValueInput;
#[allow(unused_imports)]
use mitcad_model::{
    BaseInput, BodyUid, ComponentUid, FeatureUid, ImportBody, Kernel, OccurrenceUid,
    RecomputeMonitor, SketchFrame, Transform,
};
#[allow(unused_imports)]
use std::cell::Cell;
#[allow(unused_imports)]
use std::collections::{BTreeMap, BTreeSet, HashMap};
#[allow(unused_imports)]
use std::sync::Arc;
#[allow(unused_imports)]
use std::sync::atomic::{AtomicU64, Ordering};

// The shared measuring kernel, fixtures and builders.
mod support;
#[allow(unused_imports)]
use support::{
    LARGE, SMALL, TestGeometry, add, assembly_dump, assert_parametric, at, block_dump,
    block_history, circle_sketch, decoded_small_rectangle, dump, entity, extrude, extrusion_of,
    fillet_item, gcircle, gfixed, gline, gpoint, group_sketch_dump, import, param, point_at,
    radius, rectangle_sketch, reference, replay_kernel, shapes, sketch_query, slow_profile_import,
    thread_item, timeline_dump, two_rectangles, wall_clock,
};

// The topics.
mod ahead_tests;
mod appearance_tests;
mod body_tests;
mod component_tests;
mod constraint_tests;
mod dressup_tests;
mod fallback_tests;
mod learning_tests;
mod pattern_tests;
mod primitive_tests;
mod profile_tests;
mod replay_tests;
mod sketch_tests;
mod sweep_tests;
mod thread_tests;
mod watchdog_tests;

// Joints, as-built joints, joint origins and ground items (mitcad#55).
mod joint_tests;

// Assembly relationships as constraint sets (mitcad#155).
mod relationship_tests;

// The import's outcomes on the timeline (mitcad#170).
mod timeline_note_tests;

// Items suppressed in the file as suppressed features (mitcad#180).
mod suppressed_tests;

// Components of other documents filled from their documents (mitcad#196).
mod reference_tests;

// Retries on the file's exact state keep the matching bodies (mitcad#283).
mod retry_tests;

// Results that deviate from the file's, kept at the user's choice
// (mitcad#379).
mod deviation_tests;

// Derives: bodies of other documents (mitcad#324).
mod derive_tests;

// Components' part numbers and descriptions as properties (mitcad#496).
mod property_tests;

// History replay into a document that already has bodies (mitcad#624).
mod body_scope_tests;

// Mesh bodies the file stores, as base features (mitcad#1366).
mod mesh_tests;

// A design modelled with Y up stands on Z up, in its length unit
// (mitcad#1937).
mod upright_tests;

// .ipt holes: the face a hole starts from by its direction, holes up to
// a face (mitcad#2830).
mod ipt_hole_tests;
// Ribs and boundary patches of the `.ipt` decoder (mitcad#2790).
mod rib_patch_tests;
// Holes up to an object: `OneSideToExtentDefinition` (mitcad#3960).
mod f3d_hole_extent_tests;
// Offsets of chains with an elliptical arc as sharp derived offsets
// (mitcad#4014).
mod ellipse_offset_4014_tests;
// An offset's source chain joined where two curves end at one place with
// a point each (mitcad#4134).
mod offset_chain_join_4134_tests;
// A derive made in a version of its source design that is not at hand
// (mitcad#4185).
mod derive_other_version_4185_tests;
// A relationship set between two free occurrences moves the one the file
// moves (mitcad#4245).
mod relationship_side_4245_tests;
// An extrusion of a face no history state holds, by the stored copy the
// file keeps of it (mitcad#4225).
mod stored_profile_face_4225_tests;
// Mid planes between a plane and a sketch the file no longer has
// (mitcad#4227).
mod deleted_sketch_mid_plane_4227_tests;
// A text's letters that overlap their neighbours as profiles (mitcad#2930).
mod text_letters_tests;
// A relationship at which the file puts occurrences back where it had
// them before a captured position (mitcad#4303).
mod put_back_4303_tests;
// A face lying on another one that faces the other way: the one facing
// the way the file's does (mitcad#4383).
mod split_face_side_4383_tests;
// The flat patterns a file keeps in assets of their own, counted and kept
// out of the design's bodies (mitcad#4318).
mod flat_pattern_assets_4318_tests;
// An extrusion whose profile's curve its sketch no longer has, where no
// region gives the stored result: the stored bodies, and why (mitcad#4649).
mod stale_profile_4649_tests;
// Past the history's last state, an item after one that fell back is not
// tried against states that are not there (mitcad#4919).
mod no_state_left_4919_tests;
// Only some timeline items replayed: the others take the file's bodies, and
// each one replayed starts from the file's state before it (mitcad#5992).
mod replay_only_5992_tests;
// A stored state with a face narrower than the geometric tolerance: taken
// out before the next item runs on it, and its note says so (mitcad#4822).
mod sliver_faces_4822_tests;
// A tapped hole's widening below the measures' noise relative to a large
// body still brings the minor diameter first (mitcad#4898).
mod tapped_hole_widened_large_body_4898_tests;
// A rounding that failed in the file is skipped without its definitions
// evaluated (mitcad#5288).
mod dressup_failed_in_file_5288_tests;
// An angle dimension of a part saved before 2006, as the .sldprt reader
// gives it, drives its sketch (mitcad#5458).
mod sldprt_older_angle_5458_tests;
// A plane at an angle about the root's origin axis in a component placed
// turned, through its origin links (mitcad#5112).
mod foreign_origin_plane_5112_tests;
// The copies of another document's components evaluated on the recompute's
// workers while the import fills them, as one thread does (mitcad#5920).
mod fill_workers_5920_tests;
// A split face and a rib as the .sldprt reader gives them: the faces it
// split named, the rib's ends run on to the body (mitcad#2930).
mod sldprt_split_and_rib_2930_tests;
// An extrusion read whole from the file whose result the geometry kernel
// refuses has no other profiles tried after it (mitcad#6053).
mod read_extrusion_refused_6053_tests;
// An item whose profile no longer closes in its sketch, broken in the design
// itself: the stored bodies, and its note says so (mitcad#5112).
mod opened_profile_5112_tests;
// A join whose tool touches its body along an edge only, one body as the
// file keeps it (mitcad#6282).
mod join_at_an_edge_6282_tests;
// An .ipt hole of a thread size: its diameter parameter is its tap drill,
// and it comes in bored to it, untapped (mitcad#6020).
mod ipt_tapped_hole_6020_tests;
// A large assembly's import keeps one undo step as it goes, and the time
// limit ends the walk over the timeline (mitcad#5976).
mod undo_and_time_limit_5976_tests;
// Bodies known by the items that made them, an extrusion along a direction
// of its own and a variable rounding, as the .sldprt reader gives them
// (mitcad#6526).
mod sldprt_items_6526_tests;
// A generated spur gear's teeth of the `.ipt` decoder: a gap's sketch, its
// cut and the cut's circular pattern (mitcad#6220).
mod spur_gear_6220_tests;
// The same questions about a definition whichever way it is taken: the
// bodies its join merged, the bodies before it, valid bodies (mitcad#6465).
mod judged_definitions_6465_tests;
// The rest of a large import's commands in few undo steps, and an import
// whose memory stays low ends with what it has, the occurrences where the
// file has them (mitcad#6475).
mod large_import_6475_tests;
// A fillet's next edge guesses, found and evaluated while the definition
// before them still runs on its worker (mitcad#6804).
mod guesses_ahead_6804_tests;
// Surface cuts, scales about a body's centre, trimmed and extended surfaces
// and a boundary between two sections, as the .sldprt reader gives them
// (mitcad#6547).
mod sldprt_surface_ops_6547_tests;
// Preserve Parametric History: a failed feature and those after it stay
// with their definitions, the file's bodies in none's place (mitcad#7372).
mod preserve_history_7372_tests;
// The end of a large import: the steps after the timeline recompute nothing
// however many bodies there are, the last item ends with the time limit, and
// memory that recovers late does not end the walk (mitcad#6827).
mod closing_stages_6827_tests;
