// SPDX-License-Identifier: MIT
//! Boundary, Region, Union, Subtract and Intersect (mitcad#5218), on
//! [`crate::region`]'s work.
//!
//! - **Boundary** (`boundary`, `BO`): *Pick an internal point*, as Hatch
//!   asks, with the options *Object type* (*Polyline*, the default, or
//!   *Region*) and *Islands* (*Detect*, the default, or *Ignore*). Each
//!   point makes a closed polyline or a region of the area around it and
//!   of each island bordering it; Enter ends. A point outside every closed
//!   area is refused as Hatch refuses it.
//! - **Region** (`region`, `REG`): *Select objects*; the closed ones and
//!   the closed chains of the rest become regions, the objects used are
//!   erased, what forms no loop is counted in the note.
//! - **Union** (`union`, `UNI`) and **Intersect** (`intersect`, `IN`):
//!   *Select regions* (two or more); **Subtract** (`subtract`, `SU`):
//!   *Select regions to subtract from*, then *Select regions to subtract*.
//!   The result goes into the first region selected; an empty result is
//!   refused in words.
//!
//! The made objects take the current layer and properties; each run is
//! one undo step, as every command's.

use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::region::{self, BoundaryObject, ONLY_REGIONS, RegionOp};
use crate::space::{Drafting, SpaceId};

/// The refusal of a value a step does not take.
const NO_SUCH_VALUE: &str = "This step takes no such value.";
/// The refusal of an option a step does not have.
const NO_SUCH_OPTION: &str = "This step has no such option.";

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoundaryStage {
    Pick,
    ObjectType,
    Islands,
}

/// The command `boundary`.
pub struct BoundaryCommand {
    object: BoundaryObject,
    islands: bool,
    stage: BoundaryStage,
    made: usize,
}

/// A new run of Boundary.
pub fn make_boundary() -> Box<dyn Command> {
    Box::new(BoundaryCommand {
        object: BoundaryObject::Polyline,
        islands: true,
        stage: BoundaryStage::Pick,
        made: 0,
    })
}

impl Command for BoundaryCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            BoundaryStage::Pick => Request::new(Ask::Point, "Pick an internal point")
                .option("object_type", "Object type")
                .option("islands", "Islands"),
            BoundaryStage::ObjectType => Request::new(Ask::Choice, "Object type")
                .option("polyline", "Polyline")
                .option("region", "Region")
                .default(Value::Option(
                    match self.object {
                        BoundaryObject::Polyline => "polyline",
                        BoundaryObject::Region => "region",
                    }
                    .to_string(),
                )),
            BoundaryStage::Islands => Request::new(Ask::Choice, "Island detection")
                .option("detect", "Detect")
                .option("ignore", "Ignore")
                .default(Value::Option(
                    if self.islands { "detect" } else { "ignore" }.to_string(),
                )),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (BoundaryStage::Pick, Value::Enter) => Ok(Step::Done),
            (BoundaryStage::Pick, Value::Option(id)) => {
                self.stage = match id.as_str() {
                    "object_type" => BoundaryStage::ObjectType,
                    "islands" => BoundaryStage::Islands,
                    _ => return Err(NO_SUCH_OPTION.to_string()),
                };
                Ok(Step::Next)
            }
            (BoundaryStage::ObjectType, Value::Option(id)) => {
                self.object = match id.as_str() {
                    "polyline" => BoundaryObject::Polyline,
                    "region" => BoundaryObject::Region,
                    _ => return Err(NO_SUCH_OPTION.to_string()),
                };
                self.stage = BoundaryStage::Pick;
                Ok(Step::Next)
            }
            (BoundaryStage::Islands, Value::Option(id)) => {
                self.islands = match id.as_str() {
                    "detect" => true,
                    "ignore" => false,
                    _ => return Err(NO_SUCH_OPTION.to_string()),
                };
                self.stage = BoundaryStage::Pick;
                Ok(Step::Next)
            }
            (BoundaryStage::Pick, Value::Point(p)) => {
                let made =
                    region::boundary_at(cx.drafting, cx.space, p, self.object, self.islands)?;
                self.made += made.len();
                Ok(Step::Next)
            }
            _ => Err(NO_SUCH_VALUE.to_string()),
        }
    }

    fn note(&self) -> Option<String> {
        (self.made > 0).then(|| {
            let what = match self.object {
                BoundaryObject::Polyline => plural(self.made, "polyline", "polylines"),
                BoundaryObject::Region => plural(self.made, "region", "regions"),
            };
            format!("Boundary made {what}.")
        })
    }
}

/// The command `region`.
#[derive(Default)]
pub struct RegionCommand {
    made: usize,
    not_closed: usize,
}

/// A new run of Region.
pub fn make_region() -> Box<dyn Command> {
    Box::new(RegionCommand::default())
}

impl Command for RegionCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Select objects")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handles = selected(value, cx.drafting, cx.space, |_| None)?;
        let made = region::make_regions(cx.drafting, cx.space, &handles)?;
        self.made = made.regions.len();
        self.not_closed = made.not_closed;
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        (self.made > 0).then(|| {
            let made = format!("{} made.", plural(self.made, "region", "regions"));
            match self.not_closed {
                0 => made,
                1 => format!("{made} 1 object forms no closed loop."),
                n => format!("{made} {n} objects form no closed loop."),
            }
        })
    }
}

/// The commands `union`, `subtract` and `intersect`.
pub struct RegionBooleanCommand {
    op: RegionOp,
    /// Subtract's regions to subtract from, once selected.
    keep: Option<Vec<Handle>>,
}

/// A new run of Union.
pub fn make_union() -> Box<dyn Command> {
    Box::new(RegionBooleanCommand {
        op: RegionOp::Union,
        keep: None,
    })
}

/// A new run of Subtract.
pub fn make_subtract() -> Box<dyn Command> {
    Box::new(RegionBooleanCommand {
        op: RegionOp::Subtract,
        keep: None,
    })
}

/// A new run of Intersect.
pub fn make_intersect() -> Box<dyn Command> {
    Box::new(RegionBooleanCommand {
        op: RegionOp::Intersect,
        keep: None,
    })
}

/// Refuses an entity that is no region.
fn only_regions(kind: &EntityKind) -> Option<&'static str> {
    (!matches!(kind, EntityKind::Region(_))).then_some(ONLY_REGIONS)
}

impl Command for RegionBooleanCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        let prompt = match (self.op, &self.keep) {
            (RegionOp::Subtract, None) => "Select regions to subtract from",
            (RegionOp::Subtract, Some(_)) => "Select regions to subtract",
            _ => "Select regions",
        };
        Request::new(Ask::Selection, prompt)
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handles = selected(value, cx.drafting, cx.space, only_regions)?;
        match (self.op, self.keep.take()) {
            (RegionOp::Subtract, None) => {
                self.keep = Some(handles);
                Ok(Step::Next)
            }
            (RegionOp::Subtract, Some(keep)) => {
                let result =
                    region::region_boolean(cx.drafting, cx.space, self.op, &keep, &handles);
                if result.is_err() {
                    // The same step is asked again: its regions stay.
                    self.keep = Some(keep);
                }
                result.map(|_| Step::Done)
            }
            (op, _) => {
                region::region_boolean(cx.drafting, cx.space, op, &handles, &[]).map(|_| Step::Done)
            }
        }
    }
}
