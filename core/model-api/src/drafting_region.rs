// SPDX-License-Identifier: MIT
//! Regions of 2D drafting as JSON (mitcad#5218; `reference/drafting.md` "2D
//! drafting: regions"): `drafting_boundary` makes closed polylines or
//! regions of the areas around points, `drafting_region` makes regions of
//! closed objects, `drafting_region_boolean` unites, subtracts or
//! intersects regions; each one undo step. The command line's Boundary,
//! Region, Union, Subtract and Intersect do the same by steps.
//!
//! The work is the drafting crate's (`mitcad_drafting::region`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::region::{self, BoundaryObject, RegionOp};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingRegionCommand {
        "drafting_boundary" => Boundary {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The points picked inside the areas, in the space's unit.
            points: Vec<[f64; 2]>,
            /// What each loop becomes: `polyline` (the default) or
            /// `region`.
            #[serde(default)]
            object_type: BoundaryObject,
            /// Whether the islands bordering each area make boundaries
            /// too; true when left out.
            #[serde(default = "yes")]
            islands: bool,
        },
        "drafting_region" => Region {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The objects to make regions of.
            handles: Vec<Handle>,
        },
        "drafting_region_boolean" => RegionBoolean {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// `union`, `subtract` or `intersect`.
            operation: RegionOp,
            /// The regions to unite or intersect (two or more), or to
            /// subtract from; the first takes the result.
            handles: Vec<Handle>,
            /// Subtract's regions to take away.
            #[serde(default)]
            subtract: Vec<Handle>,
        },
    }
}

fn yes() -> bool {
    true
}

fn hex(handles: &[Handle]) -> Vec<String> {
    handles.iter().map(|h| h.hex()).collect()
}

/// Runs a region command as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingRegionCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingRegionCommand::Boundary {
            drawing,
            sheet,
            points,
            object_type,
            islands,
        } => {
            if points.is_empty() {
                return Err(ApiError(
                    "drafting_boundary needs a point inside an area".to_owned(),
                ));
            }
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!("Boundary in {}", old.name);
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let mut made = Vec::new();
            for at in points {
                made.extend(
                    region::boundary_at(drafting, &id, at, object_type, islands)
                        .map_err(ApiError)?,
                );
            }
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "handles": hex(&made)}))
        }
        DraftingRegionCommand::Region {
            drawing,
            sheet,
            handles,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!("Region in {}", old.name);
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let made = region::make_regions(drafting, &id, &handles).map_err(ApiError)?;
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({
                "drawing": uid,
                "handles": hex(&made.regions),
                "erased": hex(&made.erased),
                "not_closed": made.not_closed,
            }))
        }
        DraftingRegionCommand::RegionBoolean {
            drawing,
            sheet,
            operation,
            handles,
            subtract,
        } => {
            if operation != RegionOp::Subtract && !subtract.is_empty() {
                return Err(ApiError(
                    "drafting_region_boolean takes regions to subtract only for subtract"
                        .to_owned(),
                ));
            }
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!("{} in {}", operation.name(), old.name);
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let region = region::region_boolean(drafting, &id, operation, &handles, &subtract)
                .map_err(ApiError)?;
            let area = drafting
                .space(&id)
                .and_then(|s| s.get(region))
                .and_then(|e| match &e.kind {
                    mitcad_model::drafting::EntityKind::Region(r) => Some(r.area()),
                    _ => None,
                });
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "handle": region.hex(), "area": area}))
        }
    }
}
